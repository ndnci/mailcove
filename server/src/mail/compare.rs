//! Comparison of two messages: field changes, header changes and line diffs of the text and
//! HTML bodies. Useful to review template changes between two runs.

use std::collections::BTreeMap;

use serde::Serialize;
use similar::{ChangeTag, TextDiff};

use super::parse::{html_to_text, Parsed};

#[derive(Debug, Serialize)]
pub struct DiffLine {
    /// `equal`, `insert` or `delete`.
    pub tag: &'static str,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub value: String,
}

#[derive(Debug, Serialize)]
pub struct FieldChange {
    pub field: String,
    pub left: String,
    pub right: String,
}

#[derive(Debug, Serialize)]
pub struct Comparison {
    pub identical: bool,
    /// Similarity of the text bodies, 0.0 to 1.0.
    pub similarity: f32,
    pub fields: Vec<FieldChange>,
    pub headers: Vec<FieldChange>,
    pub text: Vec<DiffLine>,
    pub html: Vec<DiffLine>,
    pub links_added: Vec<String>,
    pub links_removed: Vec<String>,
}

pub struct Side<'a> {
    pub subject: &'a str,
    pub from: &'a str,
    pub to: &'a str,
    pub parsed: &'a Parsed,
}

/// Headers that legitimately differ between two sends and only add noise.
const VOLATILE_HEADERS: [&str; 6] = ["date", "message-id", "received", "x-mailcove-received", "dkim-signature", "return-path"];

pub fn compare(left: Side<'_>, right: Side<'_>) -> Comparison {
    let mut fields = Vec::new();
    let mut field = |name: &str, l: &str, r: &str| {
        if l != r {
            fields.push(FieldChange { field: name.into(), left: l.into(), right: r.into() });
        }
    };
    field("subject", left.subject, right.subject);
    field("from", left.from, right.from);
    field("to", left.to, right.to);
    let names = |p: &Parsed| p.attachments.iter().map(|a| format!("{} ({})", a.filename, a.content_type)).collect::<Vec<_>>().join(", ");
    field("attachments", &names(left.parsed), &names(right.parsed));

    let header_map = |p: &Parsed| {
        let mut map: BTreeMap<String, String> = BTreeMap::new();
        for h in &p.headers {
            let key = h.name.to_ascii_lowercase();
            if VOLATILE_HEADERS.contains(&key.as_str()) {
                continue;
            }
            map.entry(key)
                .and_modify(|v| {
                    v.push_str(" | ");
                    v.push_str(&h.value)
                })
                .or_insert_with(|| h.value.clone());
        }
        map
    };
    let (lh, rh) = (header_map(left.parsed), header_map(right.parsed));
    let mut headers = Vec::new();
    for key in lh.keys().chain(rh.keys()).collect::<std::collections::BTreeSet<_>>() {
        let l = lh.get(key).cloned().unwrap_or_default();
        let r = rh.get(key).cloned().unwrap_or_default();
        if l != r {
            headers.push(FieldChange { field: key.clone(), left: l, right: r });
        }
    }

    let lt = readable_text(left.parsed);
    let rt = readable_text(right.parsed);
    let text_diff = TextDiff::from_lines(&lt, &rt);
    let similarity = text_diff.ratio();
    let text = lines(&text_diff);
    let lhtml = normalize_html(left.parsed.html.as_deref().unwrap_or_default());
    let rhtml = normalize_html(right.parsed.html.as_deref().unwrap_or_default());
    let html = lines(&TextDiff::from_lines(&lhtml, &rhtml));

    let links_added = right.parsed.links.iter().filter(|l| !left.parsed.links.contains(l)).cloned().collect::<Vec<_>>();
    let links_removed = left.parsed.links.iter().filter(|l| !right.parsed.links.contains(l)).cloned().collect::<Vec<_>>();
    let identical =
        fields.is_empty() && headers.is_empty() && text.iter().all(|l| l.tag == "equal") && html.iter().all(|l| l.tag == "equal");
    Comparison { identical, similarity, fields, headers, text, html, links_added, links_removed }
}

fn lines<'a>(diff: &TextDiff<'a, 'a, 'a, str>) -> Vec<DiffLine> {
    diff.iter_all_changes()
        .map(|c| DiffLine {
            tag: match c.tag() {
                ChangeTag::Equal => "equal",
                ChangeTag::Insert => "insert",
                ChangeTag::Delete => "delete",
            },
            old_line: c.old_index().map(|i| i + 1),
            new_line: c.new_index().map(|i| i + 1),
            value: c.value().trim_end_matches(['\r', '\n']).to_string(),
        })
        .collect()
}

/// The text part, or the text extracted from the HTML part for HTML-only messages, so that
/// the text diff and the similarity stay meaningful.
fn readable_text(p: &Parsed) -> String {
    match (&p.text, &p.html) {
        (Some(t), _) if !t.trim().is_empty() => t.replace("\r\n", "\n"),
        (_, Some(h)) => html_to_text(h) + "\n",
        _ => String::new(),
    }
}

/// One tag or text run per line so that HTML diffs stay readable.
fn normalize_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    for ch in html.chars() {
        match ch {
            '<' => {
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
                out.push(ch);
            }
            '>' => {
                out.push(ch);
                out.push('\n');
            }
            '\r' | '\n' => {}
            _ => out.push(ch),
        }
    }
    out.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::parse::details;

    #[test]
    fn detects_subject_and_body_changes() {
        let a = details(b"Subject: Hello\r\nFrom: a@x.io\r\n\r\nline one\r\nline two\r\n");
        let b = details(b"Subject: Hello!\r\nFrom: a@x.io\r\n\r\nline one\r\nline 2\r\n");
        let cmp = compare(
            Side { subject: "Hello", from: "a@x.io", to: "", parsed: &a },
            Side { subject: "Hello!", from: "a@x.io", to: "", parsed: &b },
        );
        assert!(!cmp.identical);
        assert_eq!(cmp.fields[0].field, "subject");
        assert!(cmp.text.iter().any(|l| l.tag == "insert" && l.value == "line 2"));
        assert!(cmp.headers.iter().any(|h| h.field == "subject"));
    }

    #[test]
    fn html_only_messages_compare_their_text() {
        let a = details(b"Subject: A\r\n\r\nWelcome aboard\r\nConfirm your email\r\n");
        let b = details(b"Subject: A\r\nContent-Type: text/html\r\n\r\n<p>Welcome aboard</p><p>Confirm your address</p>\r\n");
        let cmp = compare(Side { subject: "A", from: "", to: "", parsed: &a }, Side { subject: "A", from: "", to: "", parsed: &b });
        assert!(cmp.similarity > 0.4, "{}", cmp.similarity);
        assert!(cmp.text.iter().any(|l| l.tag == "equal" && l.value == "Welcome aboard"));
    }
}
