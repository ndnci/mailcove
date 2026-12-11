//! MIME parsing on top of `mail-parser`: index fields stored with each message and the
//! detailed view returned by the API and webhooks.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::OnceLock;

use mail_parser::{AddressList, Message, MessageParser, MessagePart, PartKind, PartRole};
use regex_lite::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EmailAddress {
    pub name: String,
    pub address: String,
}

/// Fields extracted once at ingestion time and stored in their own columns.
#[derive(Debug, Clone, Default)]
pub struct Indexed {
    pub message_id: String,
    pub subject: String,
    pub from: Option<EmailAddress>,
    pub to: Vec<EmailAddress>,
    pub cc: Vec<EmailAddress>,
    pub bcc: Vec<EmailAddress>,
    pub sent_at: Option<i64>,
    pub snippet: String,
    pub attachment_count: i64,
    pub has_html: bool,
    /// Text used for full-text search (plain body or text extracted from HTML).
    pub search_body: String,
    pub search_headers: String,
    /// Value of the `X-Mailcove-Inbox` routing header, if any.
    pub routing_header: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Header {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Attachment {
    pub index: u32,
    pub filename: String,
    pub content_type: String,
    pub size: usize,
    pub content_id: Option<String>,
    pub inline: bool,
}

/// Parsed body parts of a message.
#[derive(Debug, Clone, Serialize)]
pub struct Parsed {
    pub headers: Vec<Header>,
    pub reply_to: Vec<EmailAddress>,
    pub text: Option<String>,
    pub html: Option<String>,
    pub attachments: Vec<Attachment>,
    pub links: Vec<String>,
    pub codes: Vec<String>,
}

/// The real `text/plain` body. `mail-parser` synthesizes text from HTML-only messages without
/// separators between elements, so those fall back to our own HTML-to-text conversion.
fn plain_text(msg: &Message<'_>) -> Option<String> {
    msg.text_body().find_map(|p| match p.kind() {
        PartKind::Text => p.text().map(Cow::into_owned),
        _ => None,
    })
}

pub fn parse(raw: &[u8]) -> Option<Message<'_>> {
    MessageParser::default().parse(raw)
}

fn addresses(addr: Option<AddressList<'_>>) -> Vec<EmailAddress> {
    addr.map(|a| {
        a.mailboxes()
            .map(|x| EmailAddress {
                name: x.name().unwrap_or_default().trim().to_string(),
                address: x.address().unwrap_or_default().trim().to_string(),
            })
            .filter(|x| !x.address.is_empty() || !x.name.is_empty())
            .collect()
    })
    .unwrap_or_default()
}

/// Top-level header fields as `(name, raw value)`: known names in their canonical spelling,
/// fields whose value is not UTF-8 skipped.
fn raw_headers<'m>(msg: &'m Message<'_>) -> impl Iterator<Item = (String, &'m str)> {
    msg.headers().iter().filter_map(|h| Some((h.name().as_str().to_string(), std::str::from_utf8(h.raw_value()).ok()?)))
}

/// Attachments of the top-level message in document order: the RFC 8621 attachments plus the
/// images, audio and video displayed in the body, which `mail-parser` leaves out of its
/// attachment list when both bodies show them (an inline photo between two text parts).
fn attachment_parts<'m>(msg: &'m Message<'_>) -> impl Iterator<Item = MessagePart<'m>> {
    msg.root().parts().filter(|p| p.is_attachment() || p.role() == PartRole::MediaBody)
}

/// Content of a part: text converted to UTF-8, anything else transfer-decoded.
pub fn contents<'m>(part: &MessagePart<'m>) -> Cow<'m, [u8]> {
    match part.kind() {
        PartKind::Multipart => Cow::Borrowed(&[]),
        _ => match part.text() {
            Some(Cow::Borrowed(text)) => Cow::Borrowed(text.as_bytes()),
            Some(Cow::Owned(text)) => Cow::Owned(text.into_bytes()),
            None => part.decoded(),
        },
    }
}

pub fn index(raw: &[u8]) -> Indexed {
    let Some(msg) = parse(raw) else {
        let text = String::from_utf8_lossy(raw).to_string();
        return Indexed { snippet: snippet(&text), search_body: text, ..Default::default() };
    };
    let text = plain_text(&msg);
    let html = msg.body_html(0).map(|h| h.to_string());
    let has_html = msg.html_body().len() > 0 && html.is_some();
    let body = match (&text, &html) {
        (Some(t), _) if !t.trim().is_empty() => t.clone(),
        (_, Some(h)) => html_to_text(h),
        _ => String::new(),
    };
    let mut headers = String::new();
    for (name, value) in raw_headers(&msg) {
        headers.push_str(&name);
        headers.push_str(": ");
        headers.push_str(value.trim());
        headers.push('\n');
    }
    let header_value = |name: &str| {
        raw_headers(&msg).find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string()).filter(|v| !v.is_empty())
    };
    let tags = header_value("X-Tags")
        .or_else(|| header_value("X-Mailcove-Tags"))
        .map(|v| v.split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).take(20).collect())
        .unwrap_or_default();
    Indexed {
        message_id: msg.message_id().unwrap_or_default().to_string(),
        subject: msg.subject().unwrap_or_default().to_string(),
        from: addresses(msg.from()).into_iter().next(),
        to: addresses(msg.to()),
        cc: addresses(msg.cc()),
        bcc: addresses(msg.bcc()),
        sent_at: msg.date().map(|d| d.to_timestamp() * 1000),
        snippet: snippet(&body),
        attachment_count: attachment_parts(&msg).filter(|p| !is_inline_part(p)).count() as i64,
        has_html,
        search_body: body,
        search_headers: headers,
        routing_header: header_value("X-Mailcove-Inbox"),
        tags,
    }
}

fn is_inline_part(part: &MessagePart<'_>) -> bool {
    let inline_disposition = part.content_disposition().map(|d| d.ctype().eq_ignore_ascii_case("inline")).unwrap_or(false);
    part.content_id().is_some() && (inline_disposition || part.attachment_name().is_none())
}

pub fn details(raw: &[u8]) -> Parsed {
    let Some(msg) = parse(raw) else {
        let text = String::from_utf8_lossy(raw).to_string();
        return Parsed {
            headers: vec![],
            reply_to: vec![],
            links: extract_links(&text, None),
            codes: extract_codes(&text),
            text: Some(text),
            html: None,
            attachments: vec![],
        };
    };
    let headers = raw_headers(&msg).map(|(name, value)| Header { name, value: unfold(value) }).collect();
    let text = plain_text(&msg);
    let html = if msg.html_body().len() > 0 { msg.body_html(0).map(|h| h.to_string()) } else { None };
    let attachments = attachment_parts(&msg)
        .enumerate()
        .map(|(i, part)| Attachment {
            index: i as u32,
            filename: part.attachment_name().map(str::to_string).unwrap_or_else(|| format!("attachment-{}", i + 1)),
            content_type: content_type(&part),
            size: contents(&part).len(),
            content_id: part.content_id().map(|c| c.trim_matches(['<', '>']).to_string()),
            inline: is_inline_part(&part),
        })
        .collect();
    let plain_for_codes = match (&text, &html) {
        (Some(t), _) if !t.trim().is_empty() => t.clone(),
        (_, Some(h)) => html_to_text(h),
        _ => String::new(),
    };
    Parsed {
        headers,
        reply_to: addresses(msg.reply_to()),
        links: extract_links(text.as_deref().unwrap_or_default(), html.as_deref()),
        codes: extract_codes(&format!("{}\n{}", msg.subject().unwrap_or_default(), plain_for_codes)),
        text,
        html,
        attachments,
    }
}

pub fn content_type(part: &MessagePart<'_>) -> String {
    part.content_type()
        .map(|ct| match ct.subtype() {
            Some(sub) => format!("{}/{}", ct.ctype(), sub),
            None => ct.ctype().to_string(),
        })
        .unwrap_or_else(|| "application/octet-stream".into())
        .to_ascii_lowercase()
}

/// Returns `(filename, content type, bytes)` of attachment `index`.
pub fn attachment(raw: &[u8], index: u32) -> Option<(String, String, Vec<u8>)> {
    let msg = parse(raw)?;
    let part = attachment_parts(&msg).nth(index as usize)?;
    let name = part.attachment_name().map(str::to_string).unwrap_or_else(|| format!("attachment-{}", index + 1));
    Some((name, content_type(&part), contents(&part).into_owned()))
}

/// Returns the part referenced by `cid:<content_id>`.
pub fn part_by_cid(raw: &[u8], cid: &str) -> Option<(String, Vec<u8>)> {
    let msg = parse(raw)?;
    let part = msg.root().parts().find(|p| p.content_id().map(|c| c.trim_matches(['<', '>']) == cid).unwrap_or(false))?;
    Some((content_type(&part), contents(&part).into_owned()))
}

fn unfold(value: &str) -> String {
    value.replace("\r\n", "").replace('\n', "").trim().to_string()
}

fn snippet(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(180).collect()
}

/// Rough HTML to text conversion for search and snippets (not for display).
pub fn html_to_text(html: &str) -> String {
    static STRIP: OnceLock<Regex> = OnceLock::new();
    static BLOCKS: OnceLock<Regex> = OnceLock::new();
    static TAGS: OnceLock<Regex> = OnceLock::new();
    let strip = STRIP.get_or_init(|| Regex::new(r"(?is)<(script|style|head)[^>]*>.*?</(script|style|head)>").unwrap());
    let blocks = BLOCKS.get_or_init(|| Regex::new(r"(?i)<(br|/p|/div|/tr|/h[1-6]|/li)[^>]*>").unwrap());
    let tags = TAGS.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
    let text = strip.replace_all(html, " ");
    let text = blocks.replace_all(&text, "\n");
    let text = tags.replace_all(&text, " ");
    decode_entities(&text)
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn decode_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&amp;", "&")
}

/// Unique http(s) links found in the HTML `href`s and in the text body, in order of appearance.
pub fn extract_links(text: &str, html: Option<&str>) -> Vec<String> {
    static HREF: OnceLock<Regex> = OnceLock::new();
    static URL: OnceLock<Regex> = OnceLock::new();
    let href = HREF.get_or_init(|| Regex::new(r#"(?i)href\s*=\s*["']([^"']+)["']"#).unwrap());
    let url = URL.get_or_init(|| Regex::new(r#"https?://[^\s<>"'\)\]]+"#).unwrap());
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut push = |link: String| {
        let link = link.trim_end_matches(['.', ',', ';']).to_string();
        if (link.starts_with("http://") || link.starts_with("https://")) && seen.insert(link.clone()) {
            out.push(link);
        }
    };
    if let Some(html) = html {
        for cap in href.captures_iter(html) {
            push(decode_entities(&cap[1]));
        }
    }
    for m in url.find_iter(text) {
        push(m.as_str().to_string());
    }
    out
}

/// Likely one-time codes (OTP, verification, PIN): 4–8 digit numbers or 6–10 character
/// uppercase/digit tokens. Codes appearing near a keyword come first.
pub fn extract_codes(text: &str) -> Vec<String> {
    static DIGITS: OnceLock<Regex> = OnceLock::new();
    static ALNUM: OnceLock<Regex> = OnceLock::new();
    let digits = DIGITS.get_or_init(|| Regex::new(r"\b\d{4,8}\b").unwrap());
    let alnum = ALNUM.get_or_init(|| Regex::new(r"\b[A-Z0-9]{3,5}-?[A-Z0-9]{3,5}\b").unwrap());
    const KEYWORDS: [&str; 10] = ["code", "otp", "pin", "verification", "verify", "token", "password", "passcode", "one-time", "confirm"];
    let lower = text.to_lowercase();
    let near_keyword = |start: usize| {
        let from = start.saturating_sub(80);
        let window = lower.get(from..start).unwrap_or_default();
        KEYWORDS.iter().any(|k| window.contains(k))
    };
    let mut strong = Vec::new();
    let mut weak = Vec::new();
    let mut seen = BTreeSet::new();
    for m in digits.find_iter(text) {
        let value = m.as_str();
        // Skip years and things that are obviously dates.
        let is_year = value.len() == 4 && (value.starts_with("19") || value.starts_with("20"));
        if !seen.insert(value.to_string()) {
            continue;
        }
        if near_keyword(m.start()) {
            strong.push(value.to_string());
        } else if !is_year {
            weak.push(value.to_string());
        }
    }
    for m in alnum.find_iter(text) {
        let value = m.as_str();
        let has_digit = value.chars().any(|c| c.is_ascii_digit());
        let has_alpha = value.chars().any(|c| c.is_ascii_alphabetic());
        if has_digit && has_alpha && near_keyword(m.start()) && seen.insert(value.to_string()) {
            strong.push(value.to_string());
        }
    }
    strong.extend(weak);
    strong.truncate(10);
    strong
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "From: Alice <alice@example.com>\r\nTo: Bob <bob@example.com>, carol@example.com\r\nSubject: Verify your account\r\nMessage-ID: <abc@example.com>\r\nX-Tags: signup, welcome\r\nMIME-Version: 1.0\r\nContent-Type: multipart/alternative; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nYour verification code is 482913.\r\nOpen https://app.example.com/verify?t=abc to continue.\r\n--b\r\nContent-Type: text/html\r\n\r\n<p>Your code: <b>482913</b></p><a href=\"https://app.example.com/verify?t=abc&amp;x=1\">Verify</a>\r\n--b--\r\n";

    #[test]
    fn indexes_basic_fields() {
        let idx = index(SAMPLE.as_bytes());
        assert_eq!(idx.subject, "Verify your account");
        assert_eq!(idx.from.unwrap().address, "alice@example.com");
        assert_eq!(idx.to.len(), 2);
        assert_eq!(idx.message_id, "abc@example.com");
        assert!(idx.has_html);
        assert_eq!(idx.tags, vec!["signup", "welcome"]);
        assert!(idx.snippet.contains("482913"));
    }

    #[test]
    fn extracts_links_and_codes() {
        let d = details(SAMPLE.as_bytes());
        assert_eq!(d.codes.first().map(String::as_str), Some("482913"));
        assert!(d.links.contains(&"https://app.example.com/verify?t=abc&x=1".to_string()));
        assert!(d.links.contains(&"https://app.example.com/verify?t=abc".to_string()));
    }

    #[test]
    fn html_to_text_strips_markup() {
        assert_eq!(html_to_text("<style>p{}</style><p>Hello&nbsp;<b>world</b></p><p>Bye</p>"), "Hello world\nBye");
    }

    #[test]
    fn html_only_snippet_keeps_word_boundaries() {
        let raw = b"Subject: x\r\nContent-Type: text/html\r\n\r\n<p>Hi Carol,</p><p><b>Bob</b> invited you</p>\r\n";
        let idx = index(raw);
        assert!(idx.snippet.contains("Bob invited"), "{}", idx.snippet);
        assert!(details(raw).text.is_none());
    }

    #[test]
    fn lists_media_shown_in_the_body_as_attachments() {
        let raw = b"From: a@example.test\r\nSubject: Photo\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nLook\r\n--b\r\nContent-Type: image/jpeg; name=\"p.jpg\"\r\nContent-Disposition: inline; filename=\"p.jpg\"\r\nContent-Transfer-Encoding: base64\r\n\r\nQUJD\r\n--b\r\nContent-Type: text/plain\r\n\r\nNice?\r\n--b--\r\n";
        let d = details(raw);
        assert_eq!(d.attachments.len(), 1);
        assert_eq!((d.attachments[0].filename.as_str(), d.attachments[0].size), ("p.jpg", 3));
        assert_eq!(attachment(raw, 0).map(|a| a.2), Some(b"ABC".to_vec()));
        assert_eq!(index(raw).attachment_count, 1);
    }

    #[test]
    fn ignores_years_without_keyword() {
        assert!(extract_codes("Copyright 2026 Example").is_empty());
    }
}
