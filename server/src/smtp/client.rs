//! Minimal plaintext SMTP client used by `mailcove send` and the integration tests.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

pub struct Outgoing<'a> {
    pub from: &'a str,
    pub to: &'a [String],
    pub data: &'a [u8],
    pub credentials: Option<(&'a str, &'a str)>,
}

async fn expect(reader: &mut BufReader<TcpStream>, code: &str) -> anyhow::Result<String> {
    let last;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).await? == 0 {
            anyhow::bail!("connection closed by server");
        }
        if line.as_bytes().get(3) != Some(&b'-') {
            last = line.trim_end().to_string();
            break;
        }
    }
    if !last.starts_with(code) {
        anyhow::bail!("unexpected SMTP reply: {last}");
    }
    Ok(last)
}

async fn cmd(reader: &mut BufReader<TcpStream>, line: &str, code: &str) -> anyhow::Result<String> {
    reader.get_mut().write_all(format!("{line}\r\n").as_bytes()).await?;
    expect(reader, code).await
}

/// Sends one message and returns the final server reply.
pub async fn send(addr: &str, msg: Outgoing<'_>) -> anyhow::Result<String> {
    let stream = TcpStream::connect(addr).await?;
    let mut reader = BufReader::new(stream);
    expect(&mut reader, "220").await?;
    cmd(&mut reader, "EHLO mailcove-cli", "250").await?;
    if let Some((user, pass)) = msg.credentials {
        let token = STANDARD.encode(format!("\0{user}\0{pass}"));
        cmd(&mut reader, &format!("AUTH PLAIN {token}"), "235").await?;
    }
    cmd(&mut reader, &format!("MAIL FROM:<{}>", msg.from), "250").await?;
    for rcpt in msg.to {
        cmd(&mut reader, &format!("RCPT TO:<{rcpt}>"), "250").await?;
    }
    cmd(&mut reader, "DATA", "354").await?;
    let mut body = Vec::with_capacity(msg.data.len() + 64);
    for line in msg.data.split_inclusive(|b| *b == b'\n') {
        if line.starts_with(b".") {
            body.push(b'.');
        }
        body.extend_from_slice(line);
    }
    if !body.ends_with(b"\r\n") {
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(b".\r\n");
    reader.get_mut().write_all(&body).await?;
    let reply = expect(&mut reader, "250").await?;
    let _ = cmd(&mut reader, "QUIT", "221").await;
    Ok(reply)
}
