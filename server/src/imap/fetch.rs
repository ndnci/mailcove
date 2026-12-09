//! FETCH data items: parsing what the client asks for and rendering it from the raw message.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use mail_parser::{Address, ContentType, Message, MessagePart, MimeHeaders, PartType};

use super::lex::{is_keyword, push_literal, push_nstring, push_string, Token};
use crate::store::folders::Meta;
use crate::store::messages::Flags;

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Flags,
    Uid,
    InternalDate,
    Size,
    Envelope,
    /// `BODYSTRUCTURE`, or `BODY` (the same without the extension fields).
    Structure {
        extended: bool,
    },
    Body(BodyItem),
}

#[derive(Debug, Clone, PartialEq)]
pub struct BodyItem {
    /// Name used in the response, e.g. `BODY[HEADER]` or `RFC822.TEXT`.
    pub label: String,
    pub section: Section,
    /// `<start.length>`.
    pub partial: Option<(usize, usize)>,
    /// `BODY.PEEK[...]` does not set `\Seen`.
    pub peek: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Section {
    /// MIME part numbers, e.g. `[1, 2]` for `1.2`.
    pub path: Vec<u32>,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Kind {
    #[default]
    Whole,
    Header,
    HeaderFields {
        names: Vec<String>,
        not: bool,
    },
    Text,
    Mime,
}

impl Item {
    pub fn needs_raw(&self) -> bool {
        matches!(self, Item::Envelope | Item::Structure { .. } | Item::Body(_))
    }
    pub fn sets_seen(&self) -> bool {
        matches!(self, Item::Body(b) if !b.peek)
    }
}

/// Parses the data items of a FETCH command (a macro, one item, or a parenthesized list).
pub fn parse_items(tokens: &[Token]) -> Option<Vec<Item>> {
    let mut items = Vec::new();
    for token in tokens {
        let atom = token.atom()?;
        match atom.to_ascii_uppercase().as_str() {
            "ALL" => items.extend([Item::Flags, Item::InternalDate, Item::Size, Item::Envelope]),
            "FAST" => items.extend([Item::Flags, Item::InternalDate, Item::Size]),
            "FULL" => items.extend([Item::Flags, Item::InternalDate, Item::Size, Item::Envelope, Item::Structure { extended: false }]),
            "FLAGS" => items.push(Item::Flags),
            "UID" => items.push(Item::Uid),
            "INTERNALDATE" => items.push(Item::InternalDate),
            "RFC822.SIZE" => items.push(Item::Size),
            "ENVELOPE" => items.push(Item::Envelope),
            "BODYSTRUCTURE" => items.push(Item::Structure { extended: true }),
            "BODY" => items.push(Item::Structure { extended: false }),
            "RFC822" => items.push(body("RFC822", Kind::Whole, false)),
            "RFC822.HEADER" => items.push(body("RFC822.HEADER", Kind::Header, true)),
            "RFC822.TEXT" => items.push(body("RFC822.TEXT", Kind::Text, false)),
            _ => items.push(Item::Body(parse_body_item(atom)?)),
        }
    }
    (!items.is_empty()).then_some(items)
}

fn body(label: &str, kind: Kind, peek: bool) -> Item {
    Item::Body(BodyItem { label: label.into(), section: Section { path: vec![], kind }, partial: None, peek })
}

/// `BODY[<section>]<start.length>` and `BODY.PEEK[...]`.
fn parse_body_item(atom: &str) -> Option<BodyItem> {
    let open = atom.find('[')?;
    let close = atom.rfind(']')?;
    let peek = match atom[..open].to_ascii_uppercase().as_str() {
        "BODY" => false,
        "BODY.PEEK" => true,
        _ => return None,
    };
    let spec = atom.get(open + 1..close)?;
    let partial = match &atom[close + 1..] {
        "" => None,
        range => {
            let inner = range.strip_prefix('<')?.strip_suffix('>')?;
            let (start, len) = inner.split_once('.')?;
            Some((start.parse().ok()?, len.parse().ok()?))
        }
    };
    let mut label = format!("BODY[{spec}]");
    if let Some((start, _)) = partial {
        label.push_str(&format!("<{start}>"));
    }
    Some(BodyItem { label, section: parse_section(spec)?, partial, peek })
}

fn parse_section(spec: &str) -> Option<Section> {
    let mut rest = spec.trim();
    let mut path = Vec::new();
    loop {
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        if end == 0 {
            break;
        }
        path.push(rest[..end].parse::<u32>().ok().filter(|n| *n > 0)?);
        rest = &rest[end..];
        match rest.strip_prefix('.') {
            Some(r) => rest = r,
            None => break,
        }
    }
    let upper = rest.to_ascii_uppercase();
    let kind = if upper.is_empty() {
        Kind::Whole
    } else if upper == "HEADER" {
        Kind::Header
    } else if upper == "TEXT" {
        Kind::Text
    } else if upper == "MIME" {
        Kind::Mime
    } else if let Some(list) = upper.strip_prefix("HEADER.FIELDS.NOT") {
        Kind::HeaderFields { names: field_names(list)?, not: true }
    } else {
        Kind::HeaderFields { names: field_names(upper.strip_prefix("HEADER.FIELDS")?)?, not: false }
    };
    Some(Section { path, kind })
}

fn field_names(list: &str) -> Option<Vec<String>> {
    let inner = list.trim().strip_prefix('(')?.strip_suffix(')')?;
    Some(inner.split_whitespace().map(|n| n.trim_matches('"').to_string()).collect())
}

/// `(\Seen \Flagged keyword)`.
pub fn flags_text(flags: Flags, keywords: &[String]) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for (set, name) in [
        (flags.seen, "\\Seen"),
        (flags.answered, "\\Answered"),
        (flags.flagged, "\\Flagged"),
        (flags.deleted, "\\Deleted"),
        (flags.draft, "\\Draft"),
    ] {
        if set {
            parts.push(name);
        }
    }
    parts.extend(keywords.iter().filter(|k| is_keyword(k)).map(String::as_str));
    format!("({})", parts.join(" "))
}

pub fn internal_date(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().format("%d-%b-%Y %H:%M:%S +0000").to_string()
}

/// Renders the items of one message: the content between the parentheses of `* n FETCH (...)`.
pub fn render(items: &[Item], meta: &Meta, flags: Flags, raw: Option<&[u8]>) -> Vec<u8> {
    let parsed = raw.filter(|_| items.iter().any(|i| !matches!(i, Item::Flags | Item::Uid | Item::InternalDate | Item::Size)));
    let message = parsed.and_then(|r| mail_parser::MessageParser::default().parse(r));
    let raw = raw.unwrap_or_default();
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(b' ');
        }
        match item {
            Item::Flags => out.extend_from_slice(format!("FLAGS {}", flags_text(flags, &meta.keywords())).as_bytes()),
            Item::Uid => out.extend_from_slice(format!("UID {}", meta.uid).as_bytes()),
            Item::InternalDate => out.extend_from_slice(format!("INTERNALDATE \"{}\"", internal_date(meta.received_at)).as_bytes()),
            Item::Size => out.extend_from_slice(format!("RFC822.SIZE {}", meta.size).as_bytes()),
            Item::Envelope => {
                out.extend_from_slice(b"ENVELOPE ");
                match &message {
                    Some(m) => envelope(&mut out, m),
                    None => out.extend_from_slice(b"(NIL NIL NIL NIL NIL NIL NIL NIL NIL NIL)"),
                }
            }
            Item::Structure { extended } => {
                out.extend_from_slice(if *extended { b"BODYSTRUCTURE " } else { b"BODY " });
                match &message {
                    Some(m) => structure(&mut out, m, m.root_part(), *extended),
                    None => leaf_fallback(&mut out, raw),
                }
            }
            Item::Body(b) => {
                let bytes = section_bytes(raw, message.as_ref(), &b.section);
                let slice = match b.partial {
                    Some((start, len)) => {
                        let start = start.min(bytes.len());
                        &bytes[start..start.saturating_add(len).min(bytes.len())]
                    }
                    None => &bytes[..],
                };
                out.extend_from_slice(b.label.as_bytes());
                out.push(b' ');
                push_literal(&mut out, slice);
            }
        }
    }
    out
}

/// Offset just after the blank line ending the header block.
fn header_end(raw: &[u8]) -> usize {
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'\n' {
            if raw.get(i + 1) == Some(&b'\n') {
                return i + 2;
            }
            if raw.get(i + 1) == Some(&b'\r') && raw.get(i + 2) == Some(&b'\n') {
                return i + 3;
            }
        }
        i += 1;
    }
    raw.len()
}

/// Keeps (or drops, with `not`) the named header fields, ending with the blank line.
fn filter_headers(header: &[u8], names: &[String], not: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut keep = false;
    for line in header.split_inclusive(|b| *b == b'\n') {
        if line == b"\r\n" || line == b"\n" {
            break;
        }
        if !matches!(line.first(), Some(b' ') | Some(b'\t')) {
            let name = line.split(|b| *b == b':').next().unwrap_or_default();
            let name = String::from_utf8_lossy(name);
            keep = names.iter().any(|n| n.eq_ignore_ascii_case(name.trim())) != not;
        }
        if keep {
            out.extend_from_slice(line);
        }
    }
    out.extend_from_slice(b"\r\n");
    out
}

fn message_section(raw: &[u8], kind: &Kind) -> Vec<u8> {
    let split = header_end(raw);
    match kind {
        Kind::Whole => raw.to_vec(),
        Kind::Header => raw[..split].to_vec(),
        Kind::Text => raw[split..].to_vec(),
        Kind::HeaderFields { names, not } => filter_headers(&raw[..split], names, *not),
        Kind::Mime => Vec::new(),
    }
}

fn section_bytes(raw: &[u8], message: Option<&Message<'_>>, section: &Section) -> Vec<u8> {
    if section.path.is_empty() {
        return message_section(raw, &section.kind);
    }
    let Some((owner, part)) = message.and_then(|m| locate(m, &section.path)) else { return Vec::new() };
    let source: &[u8] = &owner.raw_message;
    let slice = |from: u32, to: u32| source.get(from as usize..(to as usize).max(from as usize)).unwrap_or_default().to_vec();
    match &section.kind {
        Kind::Whole => slice(part.offset_body, part.offset_end),
        Kind::Mime => slice(part.offset_header, part.offset_body),
        // HEADER, TEXT and HEADER.FIELDS of a part only exist for an embedded message.
        kind => match &part.body {
            PartType::Message(nested) => {
                let root = nested.root_part();
                let bytes = nested.raw_message.get(root.offset_header as usize..root.offset_end as usize).unwrap_or_default();
                message_section(bytes, kind)
            }
            _ => Vec::new(),
        },
    }
}

/// Finds the MIME part designated by an IMAP part path, with the message owning its bytes.
fn locate<'m, 'x>(message: &'m Message<'x>, path: &[u32]) -> Option<(&'m Message<'x>, &'m MessagePart<'x>)> {
    let mut owner = message;
    let mut part = message.root_part();
    for &n in path {
        if let PartType::Message(nested) = &part.body {
            owner = nested;
            part = nested.root_part();
        }
        part = match &part.body {
            PartType::Multipart(ids) => owner.parts.get(*ids.get(n as usize - 1)? as usize)?,
            _ if n == 1 => part,
            _ => return None,
        };
    }
    Some((owner, part))
}

fn raw_header(message: &Message<'_>, part: &MessagePart<'_>, name: &str) -> Option<String> {
    let header = part.headers().iter().find(|h| h.name().eq_ignore_ascii_case(name))?;
    let bytes = message.raw_message.get(header.offset_start() as usize..header.offset_end() as usize)?;
    let text = String::from_utf8_lossy(bytes);
    let unfolded = text.split(['\r', '\n']).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
    (!unfolded.is_empty()).then_some(unfolded)
}

fn push_header(out: &mut Vec<u8>, message: &Message<'_>, part: &MessagePart<'_>, name: &str) {
    push_nstring(out, raw_header(message, part, name).as_deref().map(str::as_bytes));
}

/// Display names must be ASCII in an envelope: anything else is sent as an encoded word.
fn encode_name(name: &str) -> String {
    if name.is_ascii() {
        name.to_string()
    } else {
        format!("=?UTF-8?B?{}?=", STANDARD.encode(name))
    }
}

fn push_addresses(out: &mut Vec<u8>, address: Option<&Address<'_>>) {
    let list: Vec<_> = address.map(|a| a.iter().filter(|x| x.address().is_some() || x.name().is_some()).collect()).unwrap_or_default();
    if list.is_empty() {
        out.extend_from_slice(b"NIL");
        return;
    }
    out.push(b'(');
    for addr in list {
        let (mailbox, host) = match addr.address().unwrap_or_default().rsplit_once('@') {
            Some((m, h)) => (m, Some(h)),
            None => (addr.address().unwrap_or_default(), None),
        };
        out.push(b'(');
        push_nstring(out, addr.name().map(encode_name).as_deref().map(str::as_bytes));
        out.extend_from_slice(b" NIL ");
        push_string(out, mailbox.as_bytes());
        out.push(b' ');
        push_nstring(out, host.map(str::as_bytes));
        out.push(b')');
    }
    out.push(b')');
}

/// `(date subject from sender reply-to to cc bcc in-reply-to message-id)`.
fn envelope(out: &mut Vec<u8>, message: &Message<'_>) {
    let root = message.root_part();
    out.push(b'(');
    push_header(out, message, root, "Date");
    out.push(b' ');
    push_header(out, message, root, "Subject");
    for address in [
        message.from(),
        message.sender().or(message.from()),
        message.reply_to().or(message.from()),
        message.to(),
        message.cc(),
        message.bcc(),
    ] {
        out.push(b' ');
        push_addresses(out, address);
    }
    out.push(b' ');
    push_header(out, message, root, "In-Reply-To");
    out.push(b' ');
    push_header(out, message, root, "Message-ID");
    out.push(b')');
}

fn push_params(out: &mut Vec<u8>, content_type: Option<&ContentType<'_>>, default_charset: bool) {
    let attributes = content_type.and_then(|c| c.attributes()).unwrap_or_default();
    if attributes.is_empty() {
        out.extend_from_slice(if default_charset { b"(\"CHARSET\" \"US-ASCII\")" } else { b"NIL" });
        return;
    }
    out.push(b'(');
    for (i, attribute) in attributes.iter().enumerate() {
        if i > 0 {
            out.push(b' ');
        }
        push_string(out, attribute.name.to_ascii_uppercase().as_bytes());
        out.push(b' ');
        push_string(out, attribute.value.as_bytes());
    }
    out.push(b')');
}

fn push_disposition(out: &mut Vec<u8>, part: &MessagePart<'_>) {
    match part.content_disposition() {
        Some(disposition) => {
            out.push(b'(');
            push_string(out, disposition.ctype().to_ascii_uppercase().as_bytes());
            out.push(b' ');
            push_params(out, Some(disposition), false);
            out.push(b')');
        }
        None => out.extend_from_slice(b"NIL"),
    }
}

fn structure(out: &mut Vec<u8>, message: &Message<'_>, part: &MessagePart<'_>, extended: bool) {
    let content_type = part.content_type();
    if let PartType::Multipart(ids) = &part.body {
        let children: Vec<&MessagePart<'_>> = ids.iter().filter_map(|id| message.parts.get(*id as usize)).collect();
        if !children.is_empty() {
            out.push(b'(');
            for child in children {
                structure(out, message, child, extended);
            }
            out.push(b' ');
            push_string(out, content_type.and_then(|c| c.subtype()).unwrap_or("mixed").to_ascii_uppercase().as_bytes());
            if extended {
                out.push(b' ');
                push_params(out, content_type, false);
                out.push(b' ');
                push_disposition(out, part);
                out.extend_from_slice(b" NIL NIL");
            }
            out.push(b')');
            return;
        }
    }
    let nested = match &part.body {
        PartType::Message(m) => Some(m),
        _ => None,
    };
    let (kind, subtype) = match content_type {
        Some(c) => (c.ctype().to_ascii_uppercase(), c.subtype().unwrap_or("plain").to_ascii_uppercase()),
        None if nested.is_some() => ("MESSAGE".into(), "RFC822".into()),
        None => ("TEXT".into(), "PLAIN".into()),
    };
    let body = message.raw_message.get(part.offset_body as usize..part.offset_end as usize).unwrap_or_default();
    let lines = body.iter().filter(|b| **b == b'\n').count();
    out.push(b'(');
    push_string(out, kind.as_bytes());
    out.push(b' ');
    push_string(out, subtype.as_bytes());
    out.push(b' ');
    push_params(out, content_type, kind == "TEXT");
    out.push(b' ');
    push_nstring(out, part.content_id().map(|id| format!("<{id}>")).as_deref().map(str::as_bytes));
    out.push(b' ');
    push_header(out, message, part, "Content-Description");
    out.push(b' ');
    let encoding = raw_header(message, part, "Content-Transfer-Encoding").unwrap_or_else(|| "7BIT".into());
    push_string(out, encoding.to_ascii_uppercase().as_bytes());
    out.extend_from_slice(format!(" {}", body.len()).as_bytes());
    match nested {
        Some(inner) if kind == "MESSAGE" && subtype == "RFC822" => {
            out.push(b' ');
            envelope(out, inner);
            out.push(b' ');
            structure(out, inner, inner.root_part(), extended);
            out.extend_from_slice(format!(" {lines}").as_bytes());
        }
        _ if kind == "TEXT" => out.extend_from_slice(format!(" {lines}").as_bytes()),
        _ => {}
    }
    if extended {
        out.extend_from_slice(b" NIL ");
        push_disposition(out, part);
        out.extend_from_slice(b" NIL NIL");
    }
    out.push(b')');
}

/// Structure of something `mail-parser` could not read: one plain-text part.
fn leaf_fallback(out: &mut Vec<u8>, raw: &[u8]) {
    let lines = raw.iter().filter(|b| **b == b'\n').count();
    out.extend_from_slice(format!("(\"TEXT\" \"PLAIN\" (\"CHARSET\" \"US-ASCII\") NIL NIL \"7BIT\" {} {lines})", raw.len()).as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::imap::lex::{tokenize, Piece};

    const SIMPLE: &[u8] = b"From: Ada Lovelace <ada@example.test>\r\nTo: bob@example.test\r\nSubject: Hello\r\nDate: Mon, 7 Dec 2026 10:00:00 +0000\r\nMessage-ID: <m1@example.test>\r\n\r\nFirst line\r\nSecond line\r\n";

    const MIXED: &[u8] = b"From: a@example.test\r\nSubject: Parts\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nplain body\r\n--b\r\nContent-Type: application/pdf; name=\"a.pdf\"\r\nContent-Disposition: attachment; filename=\"a.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nQUJD\r\n--b--\r\n";

    fn meta() -> Meta {
        Meta {
            id: "m".into(),
            uid: 7,
            is_read: false,
            is_starred: true,
            is_answered: false,
            is_draft: false,
            is_deleted: false,
            tags: "[\"urgent\",\"two words\"]".into(),
            size: SIMPLE.len() as i64,
            received_at: 1_796_637_600_000,
            sent_at: None,
        }
    }

    fn items(spec: &str) -> Vec<Item> {
        let tokens = tokenize(&[Piece::Text(spec.into())]).unwrap();
        parse_items(&tokens).unwrap()
    }

    fn text(items: &[Item], raw: &[u8]) -> String {
        let m = meta();
        String::from_utf8_lossy(&render(items, &m, m.flags(), Some(raw))).into_owned()
    }

    #[test]
    fn parses_items() {
        assert_eq!(items("FAST"), vec![Item::Flags, Item::InternalDate, Item::Size]);
        let parsed = items("UID BODY.PEEK[HEADER.FIELDS (FROM \"To\")]<0.5> BODY[1.2.MIME] RFC822");
        let Item::Body(fields) = &parsed[1] else { panic!() };
        assert!(fields.peek);
        assert_eq!(fields.partial, Some((0, 5)));
        assert_eq!(fields.section.kind, Kind::HeaderFields { names: vec!["FROM".into(), "TO".into()], not: false });
        assert_eq!(fields.label, "BODY[HEADER.FIELDS (FROM \"To\")]<0>");
        let Item::Body(mime) = &parsed[2] else { panic!() };
        assert_eq!((mime.section.path.clone(), mime.section.kind.clone()), (vec![1, 2], Kind::Mime));
        assert!(parsed[3].sets_seen() && !parsed[1].sets_seen());
        let tokens = tokenize(&[Piece::Text("BODY[NOPE]".into())]).unwrap();
        assert!(parse_items(&tokens).is_none());
    }

    #[test]
    fn renders_metadata_and_sections() {
        let out = text(&items("UID FLAGS RFC822.SIZE INTERNALDATE"), SIMPLE);
        assert!(out.starts_with("UID 7 FLAGS (\\Flagged urgent) RFC822.SIZE "), "{out}");
        assert!(out.contains("INTERNALDATE \"07-Dec-2026 "), "{out}");

        let out = text(&items("BODY.PEEK[HEADER.FIELDS (SUBJECT)]"), SIMPLE);
        assert_eq!(out, "BODY[HEADER.FIELDS (SUBJECT)] {18}\r\nSubject: Hello\r\n\r\n");
        let out = text(&items("BODY[TEXT]<6.4>"), SIMPLE);
        assert_eq!(out, "BODY[TEXT]<6> {4}\r\nline");
        let out = text(&items("BODY[]"), SIMPLE);
        assert!(out.ends_with("Second line\r\n") && out.starts_with(&format!("BODY[] {{{}}}", SIMPLE.len())));
    }

    #[test]
    fn renders_envelope() {
        let out = text(&items("ENVELOPE"), SIMPLE);
        assert_eq!(
            out,
            "ENVELOPE (\"Mon, 7 Dec 2026 10:00:00 +0000\" \"Hello\" ((\"Ada Lovelace\" NIL \"ada\" \"example.test\")) \
             ((\"Ada Lovelace\" NIL \"ada\" \"example.test\")) ((\"Ada Lovelace\" NIL \"ada\" \"example.test\")) \
             ((NIL NIL \"bob\" \"example.test\")) NIL NIL NIL \"<m1@example.test>\")"
        );
    }

    #[test]
    fn renders_structure_and_parts() {
        let out = text(&items("BODYSTRUCTURE"), SIMPLE);
        assert_eq!(out, "BODYSTRUCTURE (\"TEXT\" \"PLAIN\" (\"CHARSET\" \"US-ASCII\") NIL NIL \"7BIT\" 25 2 NIL NIL NIL NIL)");

        let out = text(&items("BODY"), MIXED);
        assert!(out.starts_with("BODY ((\"TEXT\" \"PLAIN\" (\"CHARSET\" \"utf-8\") NIL NIL \"7BIT\" "), "{out}");
        assert!(out.contains("(\"APPLICATION\" \"PDF\" (\"NAME\" \"a.pdf\") NIL NIL \"BASE64\" "), "{out}");
        assert!(out.ends_with(" \"MIXED\")"), "{out}");

        let out = text(&items("BODY[1]"), MIXED);
        assert!(out.contains("plain body"), "{out}");
        let out = text(&items("BODY[2.MIME]"), MIXED);
        assert!(out.contains("Content-Disposition: attachment"), "{out}");
        let out = text(&items("BODY[2]"), MIXED);
        assert!(out.contains("QUJD"), "{out}");
        assert_eq!(text(&items("BODY[5]"), MIXED), "BODY[5] {0}\r\n");
    }
}
