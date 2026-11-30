//! mboxrd import/export (RFC 4155 with `>From ` quoting), the de-facto exchange format of
//! mail clients and other catchers.

pub fn write_message(out: &mut Vec<u8>, envelope_from: &str, received_at_ms: i64, raw: &[u8]) {
    let sender = if envelope_from.is_empty() { "MAILER-DAEMON" } else { envelope_from };
    let date = chrono::DateTime::from_timestamp_millis(received_at_ms).unwrap_or_default().format("%a %b %e %H:%M:%S %Y");
    out.extend_from_slice(format!("From {sender} {date}\n").as_bytes());
    for line in raw.split(|b| *b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let unquoted = line.iter().position(|b| *b != b'>').map(|i| &line[i..]).unwrap_or(&[]);
        if unquoted.starts_with(b"From ") {
            out.push(b'>');
        }
        out.extend_from_slice(line);
        out.push(b'\n');
    }
    out.push(b'\n');
}

/// Splits an mbox file into raw RFC 5322 messages with CRLF line endings.
pub fn split(data: &[u8]) -> Vec<Vec<u8>> {
    let mut messages = Vec::new();
    let mut current: Option<Vec<u8>> = None;
    for line in data.split(|b| *b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.starts_with(b"From ") {
            if let Some(msg) = current.take() {
                messages.push(trim_trailing_blank(msg));
            }
            current = Some(Vec::new());
            continue;
        }
        let Some(msg) = current.as_mut() else { continue };
        let quoted_from = line.iter().position(|b| *b != b'>').map(|i| i > 0 && line[i..].starts_with(b"From ")).unwrap_or(false);
        msg.extend_from_slice(if quoted_from { &line[1..] } else { line });
        msg.extend_from_slice(b"\r\n");
    }
    if let Some(msg) = current {
        messages.push(trim_trailing_blank(msg));
    }
    messages.into_iter().filter(|m| !m.is_empty()).collect()
}

fn trim_trailing_blank(mut msg: Vec<u8>) -> Vec<u8> {
    while msg.ends_with(b"\r\n\r\n") {
        msg.truncate(msg.len() - 2);
    }
    msg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_with_from_quoting() {
        let a = b"Subject: A\r\n\r\nFrom the start\r\n".to_vec();
        let b = b"Subject: B\r\n\r\nbody\r\n".to_vec();
        let mut out = Vec::new();
        write_message(&mut out, "x@y.z", 0, &a);
        write_message(&mut out, "", 0, &b);
        let parsed = split(&out);
        assert_eq!(parsed, vec![a, b]);
    }
}
