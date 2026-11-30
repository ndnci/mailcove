# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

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

[Unreleased]: https://github.com/ndnci/mailcove/compare/v1.0.0...HEAD
[1.0.0]: https://github.com/ndnci/mailcove/releases/tag/v1.0.0
