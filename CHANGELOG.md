# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Changed

- **Screenshots live on their own branch.** The README and documentation images are taken in
  English by GitHub Actions, from Mailcove's demo mode with fictional data, and stored on the
  `screenshots` branch instead of the repository's history. A pull request that changes the web
  UI shows the screens it changes (before, after, pixel difference) in its description.
- **Post-quantum TLS.** SMTP and IMAP TLS (STARTTLS and implicit TLS) use the aws-lc-rs
  cryptography provider and prefer the hybrid post-quantum key exchange `X25519MLKEM768` with
  clients that support it.
- **Sturdier MIME parsing** with mail-parser 1.0: a boundary in the middle of a line no longer
  cuts a part short, damaged base64 is decoded as far as possible, and a header name with a
  space or a control character inside is no longer read as a known field.
- Building from source requires Rust 1.98 or later.

## [1.2.0] - 2026-12-09

### Added

- The web UI is available in 18 languages: English, Arabic, Chinese (Simplified), Dutch, French, German, Hindi, Indonesian, Italian, Japanese, Korean, Polish, Portuguese (Brazil), Russian, Spanish, Turkish, Ukrainian and Vietnamese. It follows the browser language, a
  language menu in the header remembers the choice, and only the active language is
  downloaded.
- Right-to-left layout for Arabic.
- Numbers in the UI are formatted for the active language.

## [1.1.0] - 2026-12-09

### Added

- Opt-in IMAP server (`imap.listen`, `--imap`) to test applications that read mail: sign in
  with an inbox SMTP credentials, `INBOX` is the captured mail, `Drafts`, `Sent` and
  client-created folders hold what clients store. STARTTLS and implicit TLS, `SEARCH`, `FETCH`,
  `STORE`, `EXPUNGE`, `APPEND`, `COPY`, `MOVE`, `IDLE`, `UIDPLUS`, `SPECIAL-USE`.
- `folder` parameter on the message endpoints and `GET /projects/{project}/folders`; messages
  expose `folder` and `uid`.
- Folder selector in the advanced mode of the UI, shown when a folder other than `INBOX`
  holds messages.
- `mailcove_imap_connections_total` and `mailcove_imap_active_connections` metrics.

### Changed

- Message lists, counters, bulk deletion and "mark all as read" apply to `INBOX` unless a
  folder is given. Nothing changes for instances that do not use IMAP.

## [1.0.0] - 2026-11-30

### Added

- Receive-only ESMTP server: PIPELINING, SIZE, 8BITMIME, SMTPUTF8, STARTTLS and implicit TLS,
  AUTH PLAIN/LOGIN, size/recipient/connection limits.
- Projects, inboxes with SMTP credentials and recipient patterns, temporary inboxes with
  automatic expiry, `X-Mailcove-Inbox` routing header, `X-Tags` tagging.
- Web UI with simple and advanced modes, realtime updates (SSE), full-text search with
  operators, sandboxed HTML preview with device widths, headers, source, attachments, links and
  one-time codes, keyboard shortcuts, light/dark themes, quick actions.
- Authentication: setup page, password sign-in with Argon2id, sessions, CSRF protection,
  rate limiting, users and instance roles, project roles, personal and project API tokens,
  OpenID Connect single sign-on, audit log.
- Automation API: `wait` (long polling), `latest`, `assert`; CLI `wait`, `latest`, `send`,
  `admin`, `healthcheck`, `config`.
- Webhooks with filters, batching, HMAC-SHA256 signatures, retries, delivery history and SSRF
  protection.
- Failure simulation per inbox: latency, rejection rate and code, disconnects, quotas, size
  limit, rejected and temporarily failed recipients.
- Email comparison, expiring share links, per-project retention and message caps, mbox/eml
  import and export, project statistics, Prometheus metrics, demo data.
- Docker images `ghcr.io/ndnci/mailcove` and `ghcr.io/ndnci/mailcove-headless` (multi-arch,
  `FROM scratch`), compose files for local and staging use, Coolify template, release binaries.
- Documentation site.

[Unreleased]: https://github.com/ndnci/mailcove/compare/v1.2.0...HEAD
[1.2.0]: https://github.com/ndnci/mailcove/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/ndnci/mailcove/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/ndnci/mailcove/releases/tag/v1.0.0
