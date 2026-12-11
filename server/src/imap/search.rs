//! SEARCH: parsing of the search keys and their evaluation against one message.
//!
//! Text keys are case-insensitive substring matches, as IMAP defines them, done on the message
//! itself instead of the full-text index (which matches word prefixes).

use chrono::NaiveDate;
use mail_parser::{AddressList, MessageParser};

use super::lex::{SeqSet, Token};
use crate::mail::parse;
use crate::store::folders::Meta;

#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    All,
    Answered(bool),
    Deleted(bool),
    Draft(bool),
    Flagged(bool),
    Seen(bool),
    /// `RECENT` / `NEW` never match and `OLD` always does: Mailcove keeps no "recent" state.
    Never,
    Keyword(String, bool),
    Before(NaiveDate),
    On(NaiveDate),
    Since(NaiveDate),
    SentBefore(NaiveDate),
    SentOn(NaiveDate),
    SentSince(NaiveDate),
    Larger(i64),
    Smaller(i64),
    /// Header name (lowercase) and the text its value must contain.
    Header(String, String),
    Body(String),
    Text(String),
    Uid(SeqSet),
    Seq(SeqSet),
    Not(Box<Key>),
    Or(Box<Key>, Box<Key>),
    And(Vec<Key>),
}

#[derive(Debug, PartialEq)]
pub enum ParseError {
    Syntax,
    Charset,
}

/// Parses the arguments of SEARCH, including an optional `CHARSET` prefix.
pub fn parse(tokens: &[Token]) -> Result<Key, ParseError> {
    let mut tokens = tokens;
    if tokens.first().and_then(Token::atom).map(|a| a.eq_ignore_ascii_case("CHARSET")).unwrap_or(false) {
        let charset = tokens.get(1).and_then(Token::text).ok_or(ParseError::Syntax)?;
        if !charset.eq_ignore_ascii_case("UTF-8") && !charset.eq_ignore_ascii_case("US-ASCII") {
            return Err(ParseError::Charset);
        }
        tokens = &tokens[2..];
    }
    let mut pos = 0;
    let mut keys = Vec::new();
    while pos < tokens.len() {
        keys.push(parse_key(tokens, &mut pos).ok_or(ParseError::Syntax)?);
    }
    match keys.len() {
        0 => Err(ParseError::Syntax),
        1 => Ok(keys.remove(0)),
        _ => Ok(Key::And(keys)),
    }
}

fn next_text(tokens: &[Token], pos: &mut usize) -> Option<String> {
    let text = tokens.get(*pos)?.text()?;
    *pos += 1;
    Some(text)
}

fn next_date(tokens: &[Token], pos: &mut usize) -> Option<NaiveDate> {
    let text = next_text(tokens, pos)?;
    NaiveDate::parse_from_str(text.trim(), "%d-%b-%Y").ok()
}

fn parse_key(tokens: &[Token], pos: &mut usize) -> Option<Key> {
    let token = tokens.get(*pos)?;
    *pos += 1;
    let atom = match token {
        Token::Open => {
            let mut keys = Vec::new();
            while tokens.get(*pos)? != &Token::Close {
                keys.push(parse_key(tokens, pos)?);
            }
            *pos += 1;
            return Some(Key::And(keys));
        }
        Token::Atom(a) => a,
        _ => return None,
    };
    let lower = |s: String| s.to_lowercase();
    Some(match atom.to_ascii_uppercase().as_str() {
        "ALL" | "OLD" => Key::All,
        "RECENT" | "NEW" => Key::Never,
        "ANSWERED" => Key::Answered(true),
        "UNANSWERED" => Key::Answered(false),
        "DELETED" => Key::Deleted(true),
        "UNDELETED" => Key::Deleted(false),
        "DRAFT" => Key::Draft(true),
        "UNDRAFT" => Key::Draft(false),
        "FLAGGED" => Key::Flagged(true),
        "UNFLAGGED" => Key::Flagged(false),
        "SEEN" => Key::Seen(true),
        "UNSEEN" => Key::Seen(false),
        "KEYWORD" => Key::Keyword(next_text(tokens, pos)?, true),
        "UNKEYWORD" => Key::Keyword(next_text(tokens, pos)?, false),
        "BEFORE" => Key::Before(next_date(tokens, pos)?),
        "ON" => Key::On(next_date(tokens, pos)?),
        "SINCE" => Key::Since(next_date(tokens, pos)?),
        "SENTBEFORE" => Key::SentBefore(next_date(tokens, pos)?),
        "SENTON" => Key::SentOn(next_date(tokens, pos)?),
        "SENTSINCE" => Key::SentSince(next_date(tokens, pos)?),
        "LARGER" => Key::Larger(next_text(tokens, pos)?.parse().ok()?),
        "SMALLER" => Key::Smaller(next_text(tokens, pos)?.parse().ok()?),
        "FROM" => Key::Header("from".into(), lower(next_text(tokens, pos)?)),
        "TO" => Key::Header("to".into(), lower(next_text(tokens, pos)?)),
        "CC" => Key::Header("cc".into(), lower(next_text(tokens, pos)?)),
        "BCC" => Key::Header("bcc".into(), lower(next_text(tokens, pos)?)),
        "SUBJECT" => Key::Header("subject".into(), lower(next_text(tokens, pos)?)),
        "HEADER" => {
            let name = lower(next_text(tokens, pos)?);
            Key::Header(name.trim_end_matches(':').to_string(), lower(next_text(tokens, pos)?))
        }
        "BODY" => Key::Body(lower(next_text(tokens, pos)?)),
        "TEXT" => Key::Text(lower(next_text(tokens, pos)?)),
        "UID" => Key::Uid(SeqSet::parse(&next_text(tokens, pos)?)?),
        "NOT" => Key::Not(Box::new(parse_key(tokens, pos)?)),
        "OR" => {
            let left = parse_key(tokens, pos)?;
            Key::Or(Box::new(left), Box::new(parse_key(tokens, pos)?))
        }
        _ => Key::Seq(SeqSet::parse(atom)?),
    })
}

/// Searchable text of a message, lowercased.
pub struct Content {
    /// `(name, raw value + decoded value)`.
    headers: Vec<(String, String)>,
    body: String,
}

impl Content {
    pub fn new(raw: &[u8]) -> Self {
        let Some(message) = MessageParser::default().parse(raw) else {
            return Self { headers: vec![], body: String::from_utf8_lossy(raw).to_lowercase() };
        };
        let people = |address: Option<AddressList<'_>>| {
            address
                .map(|a| {
                    a.mailboxes()
                        .map(|x| format!("{} {}", x.name().unwrap_or_default(), x.address().unwrap_or_default()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
                .join(" ")
        };
        let headers = message
            .headers()
            .iter()
            .filter_map(|header| Some((header.name().as_str().to_lowercase(), std::str::from_utf8(header.raw_value()).ok()?)))
            .map(|(name, value)| {
                let decoded = match name.as_str() {
                    "subject" => message.subject().unwrap_or_default().to_string(),
                    "from" => people(message.from()),
                    "to" => people(message.to()),
                    "cc" => people(message.cc()),
                    "bcc" => people(message.bcc()),
                    _ => String::new(),
                };
                let value = value.split(['\r', '\n']).map(str::trim).collect::<Vec<_>>().join(" ");
                (name, format!("{value} {decoded}").to_lowercase())
            })
            .collect();
        let mut body = String::new();
        for part in message.text_body().chain(message.html_body()) {
            if let Ok(text) = std::str::from_utf8(&parse::contents(&part)) {
                body.push_str(&text.to_lowercase());
                body.push('\n');
            }
        }
        Self { headers, body }
    }

    fn header_contains(&self, name: &str, needle: &str) -> bool {
        self.headers.iter().any(|(n, v)| n == name && v.contains(needle))
    }
}

/// What a key is evaluated against.
pub struct Target<'a> {
    pub meta: &'a Meta,
    pub seq: u32,
    pub last_seq: u32,
    pub last_uid: u32,
    /// `None` while the message body has not been loaded.
    pub content: Option<&'a Content>,
}

fn day(ms: i64) -> NaiveDate {
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().date_naive()
}

impl Key {
    /// Evaluates the key. `None` means the answer depends on the message content, which is not
    /// loaded yet.
    pub fn matches(&self, t: &Target<'_>) -> Option<bool> {
        let sent = t.meta.sent_at.map(day);
        Some(match self {
            Key::All => true,
            Key::Never => false,
            Key::Answered(v) => t.meta.is_answered == *v,
            Key::Deleted(v) => t.meta.is_deleted == *v,
            Key::Draft(v) => t.meta.is_draft == *v,
            Key::Flagged(v) => t.meta.is_starred == *v,
            Key::Seen(v) => t.meta.is_read == *v,
            Key::Keyword(k, v) => t.meta.keywords().iter().any(|tag| tag.eq_ignore_ascii_case(k)) == *v,
            Key::Before(d) => day(t.meta.received_at) < *d,
            Key::On(d) => day(t.meta.received_at) == *d,
            Key::Since(d) => day(t.meta.received_at) >= *d,
            Key::SentBefore(d) => sent.map(|s| s < *d).unwrap_or(false),
            Key::SentOn(d) => sent.map(|s| s == *d).unwrap_or(false),
            Key::SentSince(d) => sent.map(|s| s >= *d).unwrap_or(false),
            Key::Larger(n) => t.meta.size > *n,
            Key::Smaller(n) => t.meta.size < *n,
            Key::Header(name, needle) => t.content?.header_contains(name, needle),
            Key::Body(needle) => t.content?.body.contains(needle.as_str()),
            Key::Text(needle) => {
                let content = t.content?;
                content.body.contains(needle.as_str()) || content.headers.iter().any(|(_, v)| v.contains(needle.as_str()))
            }
            Key::Uid(set) => set.contains(t.meta.uid as u32, t.last_uid),
            Key::Seq(set) => set.contains(t.seq, t.last_seq),
            Key::Not(key) => !key.matches(t)?,
            Key::Or(a, b) => match (a.matches(t), b.matches(t)) {
                (Some(true), _) | (_, Some(true)) => true,
                (Some(false), Some(false)) => false,
                _ => return None,
            },
            Key::And(keys) => {
                let mut unknown = false;
                for key in keys {
                    match key.matches(t) {
                        Some(false) => return Some(false),
                        Some(true) => {}
                        None => unknown = true,
                    }
                }
                if unknown {
                    return None;
                }
                true
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::imap::lex::{tokenize, Piece};

    const RAW: &[u8] = b"From: =?UTF-8?B?QWRhIEzDqWE=?= <ada@example.test>\r\nTo: bob@example.test\r\nSubject: Quarterly Report\r\nX-Bragnan-Key: k-42\r\n\r\nThe numbers are in.\r\n";

    fn key(spec: &str) -> Key {
        parse(&tokenize(&[Piece::Text(spec.into())]).unwrap()).unwrap()
    }

    fn meta() -> Meta {
        Meta {
            id: "m".into(),
            uid: 4,
            is_read: false,
            is_starred: false,
            is_answered: false,
            is_draft: true,
            is_deleted: false,
            tags: "[\"urgent\"]".into(),
            size: 500,
            received_at: 1_796_637_600_000, // 2026-12-07
            sent_at: None,
        }
    }

    fn check(spec: &str) -> bool {
        let meta = meta();
        let content = Content::new(RAW);
        let target = Target { meta: &meta, seq: 2, last_seq: 3, last_uid: 9, content: Some(&content) };
        key(spec).matches(&target).unwrap()
    }

    #[test]
    fn parses() {
        assert_eq!(key("UNSEEN"), Key::Seen(false));
        assert_eq!(key("CHARSET UTF-8 SUBJECT \"Hello\""), Key::Header("subject".into(), "hello".into()));
        assert!(matches!(key("SINCE 1-Dec-2026 UNSEEN"), Key::And(k) if k.len() == 2));
        assert!(matches!(key("OR (FROM a TO b) NOT 1:3"), Key::Or(..)));
        let tokens = tokenize(&[Piece::Text("CHARSET KOI8-R ALL".into())]).unwrap();
        assert_eq!(parse(&tokens), Err(ParseError::Charset));
        let tokens = tokenize(&[Piece::Text("NOPE".into())]).unwrap();
        assert_eq!(parse(&tokens), Err(ParseError::Syntax));
    }

    #[test]
    fn evaluates() {
        assert!(check("ALL"));
        assert!(check("UNSEEN DRAFT UNFLAGGED KEYWORD urgent"));
        assert!(!check("SEEN"));
        assert!(check("FROM ada") && check("FROM \"léa\"") && check("TO BOB@EXAMPLE"));
        assert!(check("SUBJECT quarterly") && !check("SUBJECT monthly"));
        assert!(check("HEADER X-Bragnan-Key \"k-42\"") && !check("HEADER X-Bragnan-Key \"k-43\""));
        assert!(check("BODY numbers") && check("TEXT report") && !check("BODY report"));
        assert!(check("SINCE 7-Dec-2026") && !check("SINCE 8-Dec-2026") && check("BEFORE 8-Dec-2026") && check("ON 07-Dec-2026"));
        assert!(check("LARGER 100 SMALLER 1000"));
        assert!(check("UID 4:*") && check("2") && !check("UID 5:8") && check("OR SEEN UID 4") && check("NOT (SEEN)"));
    }

    #[test]
    fn content_is_only_needed_for_text_keys() {
        let meta = meta();
        let target = Target { meta: &meta, seq: 1, last_seq: 1, last_uid: 4, content: None };
        assert_eq!(key("UNSEEN").matches(&target), Some(true));
        assert_eq!(key("SEEN SUBJECT x").matches(&target), Some(false));
        assert_eq!(key("UNSEEN SUBJECT x").matches(&target), None);
        assert_eq!(key("OR UNSEEN SUBJECT x").matches(&target), Some(true));
    }
}
