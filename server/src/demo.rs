//! Demo data (`--demo` / `MAILCOVE_DEMO=true`): a second project, a temporary inbox and a set of
//! realistic messages (HTML, text, OTP codes, magic links, attachments, inline image).

use crate::db::now_ms;
use crate::ingest::{self, Envelope};
use crate::state::AppState;
use crate::store::{inboxes, projects};

/// 96×96 "A" logo used as the inline image of the welcome message.
const LOGO_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAGAAAABgCAYAAADimHc4AAAEyUlEQVR42u2dW29UVRiG37Vnz3lmd6y2oSlUC1gp0EGKPVASUQlKBAki1fEH+Au8M/HCxCv9B3LrlREq1kO8UGNCIhSoRChCQCQUUEtqoYcp005nvCiaOLbda2av2Wt39vveNd3H71nfu771zepUQJEa3rpchI909+gmoeI6gkHXC0Mw6HphGAy+WpUbI8HA680Gg8HXmw0Gg68XgsHg64VgMPh6IRgMvl4IBsOiVwZHv94sMBh8vRBoQV6yIEoTANqPPhtiBtCC/C1B+2EGEABFAARAEQABUARAABQB+ErmanjIXU/FMPD2urLOKRaBZ965jtHxeWaAU72x0yr7HCGATJ/l+XfzPIBY2MArO5IVnft6bx2EIABHOtCZQDxc2WM+3hBE78YoAThRpq/OmX05PN/XANbWB7GrLeboGgd3JBENGQRQ6eTr1MMTEQP7OxMEUNEkulNNFfOmh23IswC6N0bR2hhSto5orjcJoBqTbzZXsH9JsViSEoCkIkGBg5K1/7ufjElWQxYByGr/9iSsqP2j/XTjAT4+eR+3/8rbHru+MYSuDVECUDlajw9NolgEPjszWbWWhu8ANKVMPNsetz1uoQAMDE0BAD49LQfgUJeFcFAQwErq77VgSMTo5OUZjE0uWs/IrRyu3MnZnmNFDbz8dIIAVLQOjj0c/cv9XK3WRk0D6GyN4Mk19rV/br6IL4dLAEja0O7NcaxJmQTgZHR+8/M0ph78t/4fHZ/HmV9npdYE/b0WAZQqZAoc6pKr/ZebdI8NyVZDdQRQqn3bEkjFArbH3csu4LuLM0v+7sTZKeQL9nuN25pC6GyNEEAl9jN4bhpz+aWDPD61gB8uZVdVFngCQINl4rktcn1/u8lWdjJ+tTuJkCkIAAD6eyyYEsX/nYk8fry68gj/6vw0ZufsG3SpWAD7tiUIoJzWw8DD1sNKyuYK+Pr8tNI1R00DSLdE0N4cdlT9lOq45KLs+S0xNFqmvwHI7t258vscRm7lpI79fmQGEzMLtseZhsCRHr1rAq1/IxYMCFz4cAPqEwFtAfjldg6737vhzwzYm45rDT4AtDeHkW6J+BNAxiO1uM4tjNoA1CcC2NMR9wSAw90WggHhLwBHevS99FKDYW867i8AXmqI6bRDLQDam8PoaAl7CsCejjgeTQb8ASDjwZ1qwYDAa93uT8auLwMXFz9yff+ha7M48MFNx/c89X4r1kvsssv01eGjbydqOwNe2BpHg+Ty/8TZKSX3/FzyOlvXhbF5bbi2AcjuzSkWgcFhRQDOyV/HbXt0FUAqFsBLki3g09dm8ce9vJL7XhzN4frYnHR5LNMaX5UAyvkQRJX9/KNBySx4LOnuAtFVALLpXSgCXwyrBVCODbm5hdE1AG1NIWx/Qq7pdepqFn/ezyu9/4WbOfwmaUMvphN4JB6oLQDlrHxV28+/NjQs90lZyBQ47NKagN8Zp1n8rggCIACKAAiAIgACoHQAUPVfQanydffoJsEMoAURAGhDeuyHGUALoozSlKDcs5//ZQAhuBt8WpAX5wBmgXujf9kMIAR3gr+iBRFC9YNvOwcQQnWDLzUJE0L1gg8AZQWXOyjUBb6iMpTZoD5GjgLKjHA+MJWNaL/BUOUGfwNzi2mlF1jb7QAAAABJRU5ErkJggg==";

fn welcome(to: &str) -> String {
    format!(
        "From: Acme Shop <hello@acme.test>\r\nTo: {to}\r\nSubject: Welcome to Acme, confirm your email\r\nX-Tags: signup\r\nMIME-Version: 1.0\r\n\
Content-Type: multipart/related; boundary=\"rel\"\r\n\r\n--rel\r\nContent-Type: multipart/alternative; boundary=\"alt\"\r\n\r\n\
--alt\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHi there,\r\n\r\nConfirm your email: https://shop.acme.test/confirm?token=f3a9c1\r\n\r\nThe Acme team\r\n\
--alt\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<div style=\"font-family:Arial,sans-serif;max-width:520px;margin:auto\">\
<img src=\"cid:logo@acme\" width=\"48\" height=\"48\" alt=\"Acme\"><h1 style=\"color:#1565d8\">Welcome to Acme!</h1>\
<p>Thanks for signing up. Please confirm your email address.</p>\
<p><a href=\"https://shop.acme.test/confirm?token=f3a9c1\" style=\"background:#1565d8;color:#fff;padding:10px 18px;border-radius:6px;text-decoration:none\">Confirm my email</a></p>\
<p style=\"color:#888;font-size:12px\">You received this email because you created an account.</p></div>\r\n--alt--\r\n\
--rel\r\nContent-Type: image/png\r\nContent-ID: <logo@acme>\r\nContent-Disposition: inline\r\nContent-Transfer-Encoding: base64\r\n\r\n{LOGO_PNG}\r\n--rel--\r\n"
    )
}

fn otp(to: &str, code: &str) -> String {
    format!(
        "From: Acme Security <security@acme.test>\r\nTo: {to}\r\nSubject: Your Acme sign-in code\r\nX-Tags: auth\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\
Your verification code is {code}.\r\nIt expires in 10 minutes. If you did not try to sign in, ignore this message.\r\n"
    )
}

fn invoice(to: &str) -> String {
    let pdf = base64_of(b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n");
    format!(
        "From: Billing <billing@acme.test>\r\nTo: {to}\r\nCc: accounting@acme.test\r\nSubject: Invoice INV-2026-0042\r\nX-Tags: billing\r\nMIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"mix\"\r\n\r\n--mix\r\nContent-Type: text/html; charset=utf-8\r\n\r\n\
<table style=\"font-family:Arial;border-collapse:collapse\"><tr><th align=left>Item</th><th>Qty</th><th>Price</th></tr>\
<tr><td>Pro plan</td><td>1</td><td>$49.00</td></tr><tr><td><b>Total</b></td><td></td><td><b>$49.00</b></td></tr></table>\
<p>Your invoice is attached.</p>\r\n--mix\r\nContent-Type: application/pdf; name=\"INV-2026-0042.pdf\"\r\n\
Content-Disposition: attachment; filename=\"INV-2026-0042.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{pdf}\r\n--mix--\r\n"
    )
}

fn reset(to: &str) -> String {
    format!(
        "From: Acme <no-reply@acme.test>\r\nTo: {to}\r\nSubject: Reset your password\r\nMIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n\
<p>Someone asked to reset your password.</p><p><a href=\"https://shop.acme.test/reset?t=8d2e\">Choose a new password</a></p>\
<p>This link expires in one hour.</p>\r\n"
    )
}

fn base64_of(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub async fn seed(state: &AppState) -> anyhow::Result<()> {
    let db = &state.db;
    let existing: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messages").fetch_one(db).await?;
    if existing > 0 {
        return Ok(());
    }
    let err = |e: crate::error::ApiError| anyhow::anyhow!(e.message);
    let billing = match projects::get(db, "billing").await {
        Ok(p) => p,
        Err(_) => projects::create(
            db,
            projects::NewProject {
                slug: "billing",
                name: "Billing service",
                description: "Invoices and receipts",
                color: "#0e9f6e",
                retention_hours: Some(168),
                max_messages: None,
            },
        )
        .await
        .map_err(err)?,
    };
    let default = projects::get(db, projects::DEFAULT_SLUG).await.map_err(err)?;
    let ci = inboxes::create(
        db,
        inboxes::NewInbox {
            project_id: &default.id,
            slug: "ci-run-1287",
            name: "CI run #1287",
            temporary: true,
            expires_at: Some(now_ms() + 6 * 3_600_000),
            recipient_patterns: &["*@ci-1287.test".to_string()],
        },
    )
    .await;
    let samples: Vec<(String, String)> = vec![
        ("alice@example.com".into(), welcome("Alice <alice@example.com>")),
        ("bob@example.com".into(), otp("bob@example.com", "482913")),
        ("carol@ci-1287.test".into(), welcome("carol@ci-1287.test")),
        ("dave@example.com".into(), reset("dave@example.com")),
    ];
    for (rcpt, raw) in samples {
        let env =
            Envelope { from: "app@acme.test".into(), to: vec![rcpt], remote_addr: "demo".into(), auth_inbox: None, smtp_username: None };
        ingest::ingest_raw(state, env, raw.as_bytes()).await.map_err(err)?;
    }
    let billing_inbox = inboxes::default_for(db, &billing.id).await.map_err(err)?;
    for to in ["erin@example.com", "frank@example.com"] {
        let env = Envelope {
            from: "billing@acme.test".into(),
            to: vec![to.into()],
            remote_addr: "demo".into(),
            auth_inbox: Some(billing_inbox.clone()),
            smtp_username: None,
        };
        ingest::ingest_raw(state, env, invoice(to).as_bytes()).await.map_err(err)?;
    }
    if ci.is_err() {
        tracing::debug!("demo CI inbox already exists");
    }
    tracing::info!("demo data seeded");
    Ok(())
}
