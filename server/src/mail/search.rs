//! Search query language used by the UI search box and the `q` API parameter.
//!
//! ```text
//! invoice from:billing@acme.test to:"bob@example.com" subject:welcome
//! has:attachment is:unread is:starred tag:signup inbox:ci-42
//! after:2026-01-31 before:2026-02-01 header:x-campaign
//! ```
//! Free words search subject, sender, recipients, body and headers (prefix match).

use serde::Deserialize;

#[derive(Debug, Default, Clone, Deserialize)]
pub struct Filter {
    pub terms: Vec<String>,
    pub from: Vec<String>,
    pub to: Vec<String>,
    pub subject: Vec<String>,
    pub body: Vec<String>,
    pub header: Vec<String>,
    pub tags: Vec<String>,
    pub inbox: Option<String>,
    pub has_attachment: Option<bool>,
    pub has_html: Option<bool>,
    pub is_read: Option<bool>,
    pub is_starred: Option<bool>,
    /// Received at or after (Unix ms).
    pub after: Option<i64>,
    /// Received before (Unix ms).
    pub before: Option<i64>,
}

impl Filter {
    pub fn parse(query: &str) -> Self {
        let mut f = Filter::default();
        for token in tokenize(query) {
            let (key, value) = match token.split_once(':') {
                Some((k, v)) if !v.is_empty() && is_key(k) => (k.to_ascii_lowercase(), v.to_string()),
                _ => {
                    f.terms.push(token);
                    continue;
                }
            };
            match key.as_str() {
                "from" => f.from.push(value),
                "to" => f.to.push(value),
                "subject" => f.subject.push(value),
                "body" => f.body.push(value),
                "header" => f.header.push(value),
                "tag" => f.tags.push(value),
                "inbox" => f.inbox = Some(value),
                "after" | "since" => f.after = parse_date(&value, false),
                "before" | "until" => f.before = parse_date(&value, true),
                "has" => match value.to_ascii_lowercase().as_str() {
                    "attachment" | "attachments" => f.has_attachment = Some(true),
                    "html" => f.has_html = Some(true),
                    _ => {}
                },
                "is" => match value.to_ascii_lowercase().as_str() {
                    "read" => f.is_read = Some(true),
                    "unread" => f.is_read = Some(false),
                    "starred" => f.is_starred = Some(true),
                    "unstarred" => f.is_starred = Some(false),
                    _ => {}
                },
                _ => f.terms.push(token),
            }
        }
        f
    }

    pub fn merge(&mut self, other: Filter) {
        self.terms.extend(other.terms);
        self.from.extend(other.from);
        self.to.extend(other.to);
        self.subject.extend(other.subject);
        self.body.extend(other.body);
        self.header.extend(other.header);
        self.tags.extend(other.tags);
        self.inbox = other.inbox.or(self.inbox.take());
        self.has_attachment = other.has_attachment.or(self.has_attachment);
        self.has_html = other.has_html.or(self.has_html);
        self.is_read = other.is_read.or(self.is_read);
        self.is_starred = other.is_starred.or(self.is_starred);
        self.after = other.after.or(self.after);
        self.before = other.before.or(self.before);
    }

    /// FTS5 MATCH expression, or `None` when no full-text criteria are present.
    pub fn fts_match(&self) -> Option<String> {
        let mut parts = Vec::new();
        for t in &self.terms {
            if let Some(p) = phrase(t) {
                parts.push(p);
            }
        }
        let columns: [(&str, &Vec<String>); 5] = [
            ("sender", &self.from),
            ("recipients", &self.to),
            ("subject", &self.subject),
            ("body", &self.body),
            ("headers", &self.header),
        ];
        for (col, values) in columns {
            for v in values {
                if let Some(p) = phrase(v) {
                    parts.push(format!("{col} : {p}"));
                }
            }
        }
        (!parts.is_empty()).then(|| parts.join(" AND "))
    }
}

fn is_key(k: &str) -> bool {
    matches!(
        k.to_ascii_lowercase().as_str(),
        "from" | "to" | "subject" | "body" | "header" | "tag" | "inbox" | "after" | "since" | "before" | "until" | "has" | "is"
    )
}

/// Quoted FTS5 phrase with prefix matching on the last token.
fn phrase(value: &str) -> Option<String> {
    let cleaned: String = value
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    Some(format!("\"{}\"*", words.join(" ").replace('"', "\"\"")))
}

fn tokenize(query: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in query.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// Accepts RFC 3339 timestamps, `YYYY-MM-DD` dates and relative durations (`15m`, `2h`, `7d`).
pub fn parse_date(value: &str, end_of_day: bool) -> Option<i64> {
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(value) {
        return Some(dt.timestamp_millis());
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        let time = if end_of_day { date.and_hms_opt(23, 59, 59) } else { date.and_hms_opt(0, 0, 0) }?;
        return Some(time.and_utc().timestamp_millis());
    }
    parse_duration_ms(value).map(|d| crate::db::now_ms() - d)
}

/// `30s`, `15m`, `2h`, `7d` → milliseconds.
pub fn parse_duration_ms(value: &str) -> Option<i64> {
    let value = value.trim();
    let split = value.find(|c: char| !c.is_ascii_digit())?;
    let (num, unit) = value.split_at(split);
    let n: i64 = num.parse().ok()?;
    let factor = match unit {
        "ms" => 1,
        "s" => 1000,
        "m" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        "w" => 604_800_000,
        _ => return None,
    };
    n.checked_mul(factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_operators_and_terms() {
        let f = Filter::parse(r#"invoice from:billing@acme.test to:"Bob Smith" is:unread has:attachment tag:x after:2026-01-31"#);
        assert_eq!(f.terms, vec!["invoice"]);
        assert_eq!(f.from, vec!["billing@acme.test"]);
        assert_eq!(f.to, vec!["Bob Smith"]);
        assert_eq!(f.is_read, Some(false));
        assert_eq!(f.has_attachment, Some(true));
        assert_eq!(f.tags, vec!["x"]);
        assert!(f.after.is_some());
        let fts = f.fts_match().unwrap();
        assert!(fts.contains("\"invoice\"*"));
        assert!(fts.contains("sender : \"billing acme test\"*"));
    }

    #[test]
    fn fts_injection_is_neutralized() {
        let f = Filter::parse(r#"foo" OR body:* NEAR("#);
        let fts = f.fts_match().unwrap();
        assert!(!fts.contains("NEAR("));
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration_ms("15m"), Some(900_000));
        assert_eq!(parse_duration_ms("2x"), None);
    }
}
