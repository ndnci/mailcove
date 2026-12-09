# Security

Mailcove stores what your applications send — often password-reset links, one-time codes and
personal data from test fixtures. Treat a staging instance like any internal tool.

## Built-in protections

| Area | Protection |
| --- | --- |
| Mail delivery | receive-only; no code path sends mail anywhere |
| Email HTML | rendered only in a sandboxed iframe from an endpoint with a strict CSP and the `sandbox` directive (no scripts, opaque origin) |
| Attachments | served as downloads with `nosniff`; inline preview only for raster images and PDF; SVG never rendered inline |
| Application page | CSP `default-src 'self'`, no inline scripts, `frame-ancestors 'self'`, `X-Frame-Options`, `Referrer-Policy` |
| Passwords | Argon2id; minimum 10 characters; rate-limited sign-in; generic error messages |
| Sessions | 256-bit random tokens, hashed at rest, `HttpOnly`, `SameSite=Lax`, `Secure` on HTTPS, sliding expiry, revoked on password change |
| CSRF | custom header required on cookie-authenticated unsafe requests |
| API tokens | 240-bit random, hashed at rest, shown once, optional expiry, project scope and role cap |
| Share links | 192-bit random, hashed at rest, expiring, revocable |
| Authorization | enforced server-side on every handler; invisible projects answer 404 |
| SMTP | optional STARTTLS/SMTPS, refuse plaintext AUTH with `allow_insecure_auth = false`, connection/size/recipient limits, disconnect after 3 failed AUTH |
| IMAP | off by default; an account is one inbox, opened with its SMTP credentials; same TLS and `allow_insecure_auth` rules as SMTP; disconnect after 3 failed sign-ins; literal size capped by `smtp.max_message_size` |
| Webhooks | HMAC-SHA256 signatures with timestamp; SSRF guard for private networks; no redirects |
| OIDC | authorization code + PKCE + state + nonce; ID token signature and claims validated; email linking only when verified |
| Audit | security events with actor and IP, 90 days |
| Container | `FROM scratch`, non-root UID 65532, no shell |

## Recommendations for shared servers

- `mode = "staging"`, HTTPS public URL behind a reverse proxy, `trust_proxy = true`.
- `smtp.allow_insecure_auth = false` with a real certificate if SMTP crosses untrusted networks.
- `webhooks.allow_private_networks = false`.
- Leave IMAP off unless you need it: once enabled, the SMTP credentials of an inbox also let
  their holder read and delete the mail of that inbox.
- Short retention; temporary inboxes for CI.
- Restrict `/metrics` at the proxy if it is internet-facing.
- Prefer project tokens with the *viewer* or *member* role for CI.

## Reporting a vulnerability

Please follow [SECURITY.md](https://github.com/ndnci/mailcove/blob/main/SECURITY.md): report
privately through GitHub security advisories, not in public issues.
