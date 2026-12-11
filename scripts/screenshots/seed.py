#!/usr/bin/env python3
"""Fictional data for the screenshots, on top of Mailcove's demo mode (`--demo`).

    seed.py [API_URL] [SMTP_HOST:PORT]

Uses only what a user has: the HTTP API (inboxes, failure simulation, webhooks) and SMTP (four
more messages, sent after the webhooks exist so that their deliveries are real). The webhooks
point at a small receiver started by capture.sh under the fictional host names used here.
Standard library only.
"""
import json
import smtplib
import sys
import time
import urllib.request

API = (sys.argv[1] if len(sys.argv) > 1 else "http://localhost:8025").rstrip("/") + "/api/v1"
SMTP = sys.argv[2] if len(sys.argv) > 2 else "localhost:1025"
PROJECT = "default"


def call(method: str, path: str, body=None):
    data = json.dumps(body).encode() if body is not None else None
    request = urllib.request.Request(API + path, data=data, method=method, headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(request, timeout=30) as response:
        raw = response.read()
    return json.loads(raw) if raw else None


def wait_until_ready():
    for _ in range(120):
        try:
            if call("GET", f"/projects/{PROJECT}/messages?limit=10")["items"]:
                return
        except OSError:
            pass
        time.sleep(1)
    sys.exit("Mailcove did not start with its demo data.")


def message(sender: str, to: str, subject: str, tag: str, content_type: str, body: str) -> str:
    return (
        f"From: {sender}\r\nTo: {to}\r\nSubject: {subject}\r\nX-Tags: {tag}\r\nMIME-Version: 1.0\r\n"
        f"Content-Type: {content_type}\r\n\r\n{body}\r\n"
    )


WELCOME_ABOARD = message(
    "Acme Shop <hello@acme.test>",
    "Alice <alice@example.com>",
    "Welcome aboard, confirm your email",
    "signup",
    'multipart/alternative; boundary="alt"',
    "--alt\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n"
    "Hi there,\r\n\r\nConfirm your email and start your free trial: https://shop.acme.test/confirm?token=9b41e0\r\n\r\n"
    "The Acme team\r\n"
    "--alt\r\nContent-Type: text/html; charset=utf-8\r\n\r\n"
    '<div style="font-family:Arial,sans-serif;max-width:520px;margin:auto">'
    '<h1 style="color:#1565d8">Welcome aboard, Alice!</h1>'
    "<p>Thanks for joining Acme. Confirm your email address to start your free trial.</p>"
    '<p><a href="https://shop.acme.test/confirm?token=9b41e0" style="background:#1565d8;color:#fff;'
    'padding:10px 18px;border-radius:6px;text-decoration:none">Confirm my email</a></p>'
    '<p style="color:#888;font-size:12px">You received this email because you created an account.</p></div>\r\n'
    "--alt--",
)

INVITE = message(
    "Acme Team <team@acme.test>",
    "carol@example.com",
    "Bob invited you to the Design team",
    "invite",
    "text/plain; charset=utf-8",
    "Hi Carol,\r\n\r\nBob invited you to join the Design team on Acme. Accept the invitation:\r\n"
    "https://app.acme.test/invites/7c2f19\r\n\r\nThis invitation expires in 7 days.",
)

CHANGELOG = message(
    "Acme Blog <blog@acme.test>",
    "subscribers@example.com",
    "The November changelog",
    "newsletter",
    "text/html; charset=utf-8",
    '<div style="font-family:Arial,sans-serif;max-width:560px;margin:auto;color:#222">'
    "<h1>The November changelog</h1>"
    "<h2>Dark mode</h2><p>Every page of the Acme dashboard now follows your system theme.</p>"
    "<h2>Faster search</h2><p>Results show up while you type, even in large workspaces.</p>"
    '<p><a href="https://blog.acme.test/changelog/november">Read the full changelog</a></p></div>',
)

ORDER = message(
    "Acme Shop <orders@acme.test>",
    "Alice <alice@example.com>",
    "Your order #A-10482 is confirmed",
    "order",
    "text/html; charset=utf-8",
    '<div style="background:#f3f4f6;padding:36px 16px;font-family:Arial,Helvetica,sans-serif">'
    '<div style="max-width:560px;margin:auto;background:#ffffff;border-radius:12px;padding:32px 38px">'
    '<p style="margin:0 0 24px;color:#1565d8;font-size:22px;font-weight:bold">Acme Shop</p>'
    '<h1 style="margin:0 0 6px;font-size:28px;color:#111827">Thanks for your order, Alice!</h1>'
    '<p style="margin:0 0 28px;color:#4b5563;font-size:16px">Order <b>#A-10482</b> is confirmed and will ship '
    "within 2 business days.</p>"
    '<table width="100%" style="border-collapse:collapse;font-size:15px;color:#1f2937">'
    '<tr><td style="padding:10px 0;border-bottom:1px solid #e5e7eb">Wireless keyboard</td>'
    '<td align="right" style="padding:10px 0;border-bottom:1px solid #e5e7eb">1 &times; $79.00</td></tr>'
    '<tr><td style="padding:10px 0;border-bottom:1px solid #e5e7eb">USB-C hub, 7 ports</td>'
    '<td align="right" style="padding:10px 0;border-bottom:1px solid #e5e7eb">2 &times; $34.50</td></tr>'
    '<tr><td style="padding:12px 0"><b>Total</b></td><td align="right" style="padding:12px 0"><b>$148.00</b></td></tr>'
    "</table>"
    '<p style="margin:26px 0"><a href="https://shop.acme.test/orders/A-10482" style="display:inline-block;'
    "background:#1565d8;color:#ffffff;padding:12px 24px;border-radius:6px;text-decoration:none;font-weight:bold;"
    'font-size:17px">Track my order</a></p>'
    '<p style="margin:0;color:#9ca3af;font-size:12px">Acme Shop &middot; 1 Example Street &middot; '
    'You receive this email because you placed an order. <a href="https://shop.acme.test/account/emails" '
    'style="color:#9ca3af">Email preferences</a></p>'
    "</div></div>",
)


def send(envelope_from: str, rcpt: str, raw: str):
    host, port = SMTP.rsplit(":", 1)
    # A fixed HELO name: the runner's host name would change the Received header, and the size.
    with smtplib.SMTP(host, int(port), local_hostname="app.acme.test", timeout=30) as smtp:
        smtp.sendmail(envelope_from, [rcpt], raw.encode())


def main():
    wait_until_ready()

    # Inboxes: a permanent one with SMTP credentials and failure simulation, a temporary one
    # for a pull request preview (the demo already has a temporary inbox for a CI run).
    call("POST", f"/projects/{PROJECT}/inboxes", {"name": "Chaos testing", "slug": "chaos", "with_credentials": True})
    call(
        "PATCH",
        f"/projects/{PROJECT}/inboxes/chaos",
        {
            "simulation": {
                "enabled": True,
                "latency_ms": 1500,
                "latency_jitter_ms": 500,
                "reject_rate": 10,
                "reject_code": 451,
                "reject_message": "Try again later",
                "disconnect_rate": 5,
            }
        },
    )
    call(
        "POST",
        f"/projects/{PROJECT}/inboxes",
        {
            "name": "PR #512 preview",
            "slug": "pr-512-preview",
            "temporary": True,
            "ttl": "3d",
            "recipient_patterns": ["*@pr-512.test"],
            "with_credentials": True,
        },
    )

    # Webhooks: one request per message, and a digest of three messages per request.
    notifier = call(
        "POST", f"/projects/{PROJECT}/webhooks", {"name": "CI notifier", "url": "http://ci.example.com/hooks/mailcove"}
    )
    call(
        "POST",
        f"/projects/{PROJECT}/webhooks",
        {"name": "Slack digest", "url": "http://hooks.slack.example.com/services/T0001/B0002/mailcove", "batch_size": 3},
    )

    # More mail, through SMTP like any application would send it.
    for envelope_from, rcpt, raw in (
        ("hello@acme.test", "alice@example.com", WELCOME_ABOARD),
        ("team@acme.test", "carol@example.com", INVITE),
        ("blog@acme.test", "subscribers@example.com", CHANGELOG),
        ("orders@acme.test", "alice@example.com", ORDER),
    ):
        send(envelope_from, rcpt, raw)
        time.sleep(1.2)

    for _ in range(60):
        deliveries = call("GET", f"/projects/{PROJECT}/webhooks/{notifier['id']}/deliveries?limit=50")
        if len(deliveries) >= 4 and all(d.get("status") == "success" for d in deliveries):
            print(f"Seeded: {len(deliveries)} webhook deliveries.")
            return
        time.sleep(1)
    sys.exit(f"The webhook deliveries did not complete: {deliveries}")


if __name__ == "__main__":
    main()
