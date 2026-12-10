# Webhooks

A webhook calls your URL as soon as matching emails arrive — with **everything** about them:
subject, addresses, text and HTML bodies, headers, links, one-time codes, attachments (optionally
with their content) and optionally the raw message. No polling.

Create them in <UiPath :items="['Webhooks', 'New webhook']" /> (project admins) or with
`POST /api/v1/projects/{project}/webhooks`.

<Screenshot name="webhooks" alt="Webhooks and their deliveries in Mailcove" caption="Webhooks and deliveries" />

## Options

| Option | Description |
| --- | --- |
| URL | `http(s)` endpoint receiving a JSON `POST` |
| Inbox | all inboxes or a single one |
| Filters | recipient glob, sender glob, subject contains, required tags |
| Batch size | send one request every **N** messages (“notify me when 3 emails arrived”) |
| Time window | flush a partial batch after N seconds (0 = wait for the full batch) |
| Include attachments | base64 content of each attachment (up to `webhooks.max_inline_attachment`, 5 MiB) |
| Include raw | the full RFC 5322 source, base64 |
| Enabled | pause without deleting |

## Payload

```http
POST /your/endpoint
Content-Type: application/json
X-Mailcove-Event: messages.received
X-Mailcove-Delivery: 01a2…
X-Mailcove-Timestamp: 1796052436
X-Mailcove-Signature: sha256=5d1c…
```

```json
{
  "event": "messages.received",
  "delivery_id": "01a2…",
  "webhook": { "id": "…", "name": "CI notifier" },
  "project": { "id": "…", "slug": "shop", "name": "Shop" },
  "inbox": null,
  "count": 2,
  "messages": [
    {
      "id": "…",
      "subject": "Your sign-in code",
      "from": { "name": "Acme", "address": "security@acme.test" },
      "to": [{ "name": "", "address": "bob@example.com" }],
      "cc": [], "bcc": [], "reply_to": [],
      "envelope_from": "app@acme.test", "envelope_to": ["bob@example.com"],
      "text": "Your verification code is 482913.",
      "html": null,
      "headers": [{ "name": "Subject", "value": "Your sign-in code" }],
      "links": [],
      "codes": ["482913"],
      "tags": ["auth"],
      "attachments": [{ "index": 0, "filename": "a.pdf", "content_type": "application/pdf", "size": 1024, "url": "…", "content_base64": "JVBERi0…" }],
      "received_at": "2026-11-30T15:27:16.694Z",
      "urls": { "raw": "…", "html": "…", "ui": "…" }
    }
  ],
  "sent_at": "2026-11-30T15:27:17.002Z"
}
```

## Verifying signatures

The signature is `HMAC-SHA256(secret, "<timestamp>.<raw body>")`, hex encoded. Reject stale
timestamps (e.g. older than 5 minutes) to prevent replays.

```js
import crypto from 'node:crypto'

export function verify(headers, rawBody, secret) {
  const timestamp = headers['x-mailcove-timestamp']
  const expected = 'sha256=' + crypto.createHmac('sha256', secret).update(`${timestamp}.${rawBody}`).digest('hex')
  const given = headers['x-mailcove-signature'] ?? ''
  return Math.abs(Date.now() / 1000 - Number(timestamp)) < 300 && given.length === expected.length && crypto.timingSafeEqual(Buffer.from(given), Buffer.from(expected))
}
```

```python
import hmac, hashlib, time

def verify(headers, raw_body: bytes, secret: str) -> bool:
    ts = headers["X-Mailcove-Timestamp"]
    expected = "sha256=" + hmac.new(secret.encode(), f"{ts}.".encode() + raw_body, hashlib.sha256).hexdigest()
    return abs(time.time() - int(ts)) < 300 and hmac.compare_digest(expected, headers["X-Mailcove-Signature"])
```

## Delivery and retries

- Any `2xx` is a success. Other statuses, timeouts (`webhooks.timeout_secs`) and network errors
  are retried with exponential backoff (5 s, 10 s, 20 s … up to 10 minutes) up to
  `webhooks.max_attempts` attempts.
- Payloads are rebuilt from the database on each attempt; deleted messages are skipped.
- Redirects are not followed.
- The last deliveries (status, attempts, response code, duration, error) are listed on the
  webhook page, where you can **send a test** or **redeliver**.

## Security

On shared servers set `webhooks.allow_private_networks = false`: webhooks to loopback, private,
link-local and CGNAT addresses are then refused (checked when saving and before each delivery),
which prevents using Mailcove to probe your internal network.
