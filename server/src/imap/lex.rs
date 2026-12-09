//! IMAP command syntax: tokens, sequence sets and the encoding of strings in responses.

/// One piece of a command as read from the wire: a line of text, or a literal (`{n}` + bytes).
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Text(String),
    Literal(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// Unquoted word. A bracketed section stays inside it: `BODY.PEEK[HEADER.FIELDS (FROM)]<0.9>`.
    Atom(String),
    /// Quoted string or literal.
    Str(Vec<u8>),
    Open,
    Close,
}

impl Token {
    /// Text of an atom or a string (an "astring").
    pub fn text(&self) -> Option<String> {
        match self {
            Token::Atom(a) => Some(a.clone()),
            Token::Str(s) => Some(String::from_utf8_lossy(s).into_owned()),
            _ => None,
        }
    }

    pub fn atom(&self) -> Option<&str> {
        match self {
            Token::Atom(a) => Some(a),
            _ => None,
        }
    }
}

/// If the line announces a literal, returns `(text before it, size, non-synchronizing)`.
pub fn literal_marker(line: &str) -> Option<(&str, usize, bool)> {
    let body = line.strip_suffix('}')?;
    let open = body.rfind('{')?;
    let spec = &body[open + 1..];
    let (digits, non_sync) = match spec.strip_suffix('+') {
        Some(d) => (d, true),
        None => (spec, false),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((&body[..open], digits.parse().ok()?, non_sync))
}

pub fn tokenize(pieces: &[Piece]) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Literal(bytes) => tokens.push(Token::Str(bytes.clone())),
            Piece::Text(text) => tokenize_text(text, &mut tokens)?,
        }
    }
    Some(tokens)
}

fn tokenize_text(text: &str, tokens: &mut Vec<Token>) -> Option<()> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' => i += 1,
            b'(' => {
                tokens.push(Token::Open);
                i += 1;
            }
            b')' => {
                tokens.push(Token::Close);
                i += 1;
            }
            b'"' => {
                let mut value = Vec::new();
                i += 1;
                loop {
                    match *bytes.get(i)? {
                        b'"' => break,
                        b'\\' => {
                            value.push(*bytes.get(i + 1)?);
                            i += 2;
                        }
                        b => {
                            value.push(b);
                            i += 1;
                        }
                    }
                }
                i += 1;
                tokens.push(Token::Str(value));
            }
            _ => {
                let start = i;
                let mut depth = 0usize;
                while i < bytes.len() {
                    match bytes[i] {
                        b'[' => depth += 1,
                        b']' => depth = depth.saturating_sub(1),
                        b' ' | b'\t' | b'(' | b')' if depth == 0 => break,
                        _ => {}
                    }
                    i += 1;
                }
                tokens.push(Token::Atom(text[start..i].to_string()));
            }
        }
    }
    Some(())
}

/// Splits a parenthesized list off the front of `tokens`; a single token counts as a list of one.
pub fn take_list(tokens: &[Token]) -> Option<(&[Token], &[Token])> {
    match tokens.first()? {
        Token::Open => {
            let mut depth = 0usize;
            for (i, token) in tokens.iter().enumerate() {
                match token {
                    Token::Open => depth += 1,
                    Token::Close => {
                        depth -= 1;
                        if depth == 0 {
                            return Some((&tokens[1..i], &tokens[i + 1..]));
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        Token::Close => None,
        _ => Some((&tokens[..1], &tokens[1..])),
    }
}

/// A sequence set such as `1,3:5,10:*`. `*` is stored as `u32::MAX`.
#[derive(Debug, Clone, PartialEq)]
pub struct SeqSet(pub Vec<(u32, u32)>);

impl SeqSet {
    pub fn parse(s: &str) -> Option<Self> {
        let number = |n: &str| if n == "*" { Some(u32::MAX) } else { n.parse::<u32>().ok().filter(|v| *v > 0) };
        let mut ranges = Vec::new();
        for part in s.split(',') {
            let range = match part.split_once(':') {
                Some((a, b)) => (number(a)?, number(b)?),
                None => {
                    let n = number(part)?;
                    (n, n)
                }
            };
            ranges.push(range);
        }
        (!ranges.is_empty()).then_some(SeqSet(ranges))
    }

    /// Whether `n` is in the set, `largest` being the value `*` stands for.
    pub fn contains(&self, n: u32, largest: u32) -> bool {
        self.0.iter().any(|&(a, b)| {
            let a = if a == u32::MAX { largest } else { a };
            let b = if b == u32::MAX { largest } else { b };
            (a.min(b)..=a.max(b)).contains(&n)
        })
    }
}

/// Compact form of a list of UIDs for `APPENDUID` / `COPYUID` (`1:3,7`).
pub fn uid_set(uids: &[i64]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < uids.len() {
        let start = uids[i];
        let mut end = start;
        while i + 1 < uids.len() && uids[i + 1] == end + 1 {
            i += 1;
            end = uids[i];
        }
        if !out.is_empty() {
            out.push(',');
        }
        out.push_str(&if start == end { start.to_string() } else { format!("{start}:{end}") });
        i += 1;
    }
    out
}

/// Appends an IMAP string: quoted when it is short printable ASCII, a literal otherwise.
pub fn push_string(out: &mut Vec<u8>, value: &[u8]) {
    let quotable = value.len() <= 512 && value.iter().all(|b| (0x20..0x7f).contains(b));
    if quotable {
        out.push(b'"');
        for &b in value {
            if b == b'"' || b == b'\\' {
                out.push(b'\\');
            }
            out.push(b);
        }
        out.push(b'"');
    } else {
        push_literal(out, value);
    }
}

pub fn push_literal(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(format!("{{{}}}\r\n", value.len()).as_bytes());
    out.extend_from_slice(value);
}

/// Appends a string, or `NIL` when absent.
pub fn push_nstring(out: &mut Vec<u8>, value: Option<&[u8]>) {
    match value {
        Some(v) => push_string(out, v),
        None => out.extend_from_slice(b"NIL"),
    }
}

/// Whether a tag can be shown as an IMAP keyword (an atom).
pub fn is_keyword(tag: &str) -> bool {
    !tag.is_empty() && tag.bytes().all(|b| b > 0x20 && b < 0x7f && !matches!(b, b'(' | b')' | b'{' | b'%' | b'*' | b'"' | b'\\' | b']'))
}

/// `*` and `%` wildcards of LIST. Folders are flat, so both match any run of characters.
pub fn list_match(pattern: &str, name: &str) -> bool {
    fn inner(p: &[u8], n: &[u8]) -> bool {
        match p.first() {
            None => n.is_empty(),
            Some(b'*') | Some(b'%') => (0..=n.len()).any(|i| inner(&p[1..], &n[i..])),
            Some(c) => n.first().map(|d| d.eq_ignore_ascii_case(c) || d == c).unwrap_or(false) && inner(&p[1..], &n[1..]),
        }
    }
    if pattern.eq_ignore_ascii_case("INBOX") {
        return name == "INBOX";
    }
    inner(pattern.as_bytes(), name.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex(line: &str) -> Vec<Token> {
        tokenize(&[Piece::Text(line.into())]).unwrap()
    }

    #[test]
    fn tokens() {
        assert_eq!(
            lex(r#"a1 LOGIN "ada" "p\"w""#),
            vec![Token::Atom("a1".into()), Token::Atom("LOGIN".into()), Token::Str(b"ada".to_vec()), Token::Str(b"p\"w".to_vec())]
        );
        let fetch = lex("a UID FETCH 1:* (UID BODY.PEEK[HEADER.FIELDS (FROM TO)]<0.10>)");
        assert_eq!(fetch[4], Token::Open);
        assert_eq!(fetch[6], Token::Atom("BODY.PEEK[HEADER.FIELDS (FROM TO)]<0.10>".into()));
        assert_eq!(fetch[7], Token::Close);
        assert!(tokenize(&[Piece::Text("a LOGIN \"open".into())]).is_none());
    }

    #[test]
    fn literals() {
        assert_eq!(literal_marker("a APPEND Drafts {310}"), Some(("a APPEND Drafts ", 310, false)));
        assert_eq!(literal_marker("a LOGIN {3+}"), Some(("a LOGIN ", 3, true)));
        assert_eq!(literal_marker("a SEARCH SUBJECT {x}"), None);
        let tokens = tokenize(&[Piece::Text("a LOGIN ".into()), Piece::Literal(b"ada".to_vec()), Piece::Text(" pw".into())]).unwrap();
        assert_eq!(tokens[2], Token::Str(b"ada".to_vec()));
        assert_eq!(tokens[3], Token::Atom("pw".into()));
    }

    #[test]
    fn lists() {
        let tokens = lex("(\\Seen \\Draft) rest");
        let (list, rest) = take_list(&tokens).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(rest, &[Token::Atom("rest".into())]);
        let single = lex("\\Seen");
        let (one, _) = take_list(&single).unwrap();
        assert_eq!(one.len(), 1);
    }

    #[test]
    fn sequence_sets() {
        let set = SeqSet::parse("1,3:5,9:*").unwrap();
        assert!(set.contains(1, 20) && set.contains(4, 20) && set.contains(20, 20));
        assert!(!set.contains(2, 20) && !set.contains(8, 20));
        // `n:*` always includes the last message, even when n is beyond it.
        assert!(SeqSet::parse("50:*").unwrap().contains(20, 20));
        assert!(SeqSet::parse("0").is_none() && SeqSet::parse("a").is_none());
        assert_eq!(uid_set(&[1, 2, 3, 7, 9, 10]), "1:3,7,9:10");
    }

    #[test]
    fn strings() {
        let mut out = Vec::new();
        push_string(&mut out, b"a \"b\"");
        assert_eq!(out, b"\"a \\\"b\\\"\"");
        let mut out = Vec::new();
        push_string(&mut out, "é".as_bytes());
        assert_eq!(out, b"{2}\r\n\xc3\xa9");
        assert!(is_keyword("urgent") && !is_keyword("two words") && !is_keyword(""));
        assert!(list_match("*", "Drafts") && list_match("inbox", "INBOX") && list_match("Dr%", "Drafts") && !list_match("Sent", "Drafts"));
    }
}
