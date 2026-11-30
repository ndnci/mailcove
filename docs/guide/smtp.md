# Sending mail to Mailcove

Mailcove speaks ESMTP on port **1025** (configurable) with `PIPELINING`, `SIZE`, `8BITMIME`,
`SMTPUTF8`, `ENHANCEDSTATUSCODES`, `STARTTLS` and `AUTH PLAIN LOGIN`. It accepts every recipient
and **never relays anything**: there is no outbound SMTP code in Mailcove at all.

## Authentication

| Mode | Behaviour |
| --- | --- |
| `local` (default) | Authentication is optional. Credentials of an inbox route mail to it; unknown credentials are accepted and ignored. |
| `staging` | `AUTH` is required before `MAIL FROM` (`530 5.7.0` otherwise) and credentials must belong to an inbox. |

Force either behaviour with `smtp.require_auth = true|false`.

Create credentials on an inbox (<UiPath :items="['Inboxes', 'Create credentials']" />) or with
the API:

```sh
curl -X POST "$MAILCOVE_URL/api/v1/projects/shop/inboxes/default/credentials" \
  -H "Authorization: Bearer $MAILCOVE_TOKEN" -H "Content-Type: application/json" -d '{}'
# {"username":"shop","password":"k3…","smtp":{"hostname":"mailcove","port":1025}}
```

Passwords are generated (24 random characters) unless you provide one, stored as Argon2 hashes,
and shown once.

## TLS

```toml
[smtp]
tls = true                    # offer STARTTLS on the main port
tls_listen = "0.0.0.0:1465"   # optional implicit TLS (SMTPS)
tls_cert = "/certs/fullchain.pem"
tls_key = "/certs/privkey.pem"
allow_insecure_auth = false   # refuse AUTH before STARTTLS
```

Without `tls_cert`/`tls_key`, a self-signed certificate is generated at start-up: fine for
development (tell your client not to verify it), use a real certificate on staging.

## Routing

Each message lands in exactly one inbox, chosen in this order:

1. **SMTP credentials** → the inbox owning them. Inside that project, an `X-Mailcove-Inbox: <slug>`
   header or a matching [recipient pattern](./projects#recipient-patterns) can pick a more
   specific inbox.
2. **`X-Mailcove-Inbox` header** (without credentials): `project/inbox`, `project`, or `inbox` (in
   the default project).
3. **Recipient patterns** of any inbox, e.g. `*@ci-42.test`.
4. The **default inbox of the default project**.

## Limits

| Setting | Default | Reply when exceeded |
| --- | --- | --- |
| `smtp.max_message_size` | 25 MiB | `552 5.3.4` |
| `smtp.max_recipients` | 500 | `452 4.5.3` |
| `smtp.max_connections` | 512 | `421 4.3.2` |

Each accepted message gets a `Received:` trace header and the reply `250 2.0.0 Ok: queued as <id>`,
where `<id>` is the Mailcove message id usable with the API.

## Tagging messages

Add `X-Tags: signup, welcome` (or `X-Mailcove-Tags`) to tag messages at the source, then search
with `tag:signup` or filter webhooks on tags.
