# Architecture

## Product vision

Mailcove is the mail catcher you can run anywhere: as light as the classic local tools, but with
the authentication, multi-project isolation and automation features that shared staging servers
and CI pipelines need. Success criteria: starts in milliseconds, idles at a few MB of RAM, ships as
one ~10 MB image, and lets a test read an email with one HTTP call.

## Overview

```text
                ┌────────────────────────── mailcove (one process) ──────────────────────────┐
  SMTP :1025 ──►│ smtp::session ─► ingest (route → parse → store) ─► SQLite (WAL, FTS5)      │
  (STARTTLS,    │                         │                                                   │
   AUTH)        │                         └─► EventHub (broadcast) ─┬─► SSE /api/v1/events    │
                │                                                   ├─► wait / assert waiters │
  HTTP :8025 ──►│ axum router ─► auth (cookie | bearer) ─► authz ─► ├─► webhook batcher ─► worker ─► your URL
                │   /api/v1/*  REST          /healthz /metrics      │                         │
                │   /*         embedded UI (rust-embed)             ├─ retention sweeper      │
  IMAP :1143 ──►│ imap::session ─► store (folders, UIDs, flags) ◄───┘  (opt-in, reads inboxes)│
                └─────────────────────────────────────────────────────────────────────────────┘
```

| Module (`server/src`) | Responsibility |
| --- | --- |
| `smtp/` | receive-only ESMTP server (state machine on Tokio), STARTTLS/SMTPS (rustls), AUTH, fault simulation |
| `imap/` | opt-in IMAP4rev1 server for applications that read mail: one inbox per account, folders, `FETCH`/`SEARCH`/`STORE`/`APPEND`, `IDLE` fed by the event hub |
| `ingest.rs` | routing to project/inbox, storage, retention cap, event publication |
| `mail/` | MIME parsing (`mail-parser`), link and OTP extraction, search language, diff, mbox |
| `store/` | SQL access per aggregate (projects, inboxes, messages, users, tokens, shares, webhooks, audit) |
| `auth/`, `authz.rs` | sessions, tokens, OIDC; principal and role checks |
| `api/` | REST handlers, automation endpoints, SSE, public share routes |
| `webhooks.rs` | batching, signing, retries |
| `retention.rs` | housekeeping |
| `ui.rs` | embedded single-page app with SPA fallback and CSP |
| `cli.rs` | `serve`, `wait`, `latest`, `send`, `admin`, `healthcheck`, `config` |

The web UI (`web/`) is a static single-page application compiled by Vite and embedded into the
binary at build time.

## Technology choices

| Choice | Why | Impact |
| --- | --- | --- |
| **Rust + Tokio** | memory safety for a network service parsing untrusted input; tiny static binaries; no GC pauses | perf ++, size ++, DX: longer compile times |
| **axum + tower-http** | thin, composable, Tokio-native; compression, timeouts, headers as layers | maintainability ++ |
| **Hand-written SMTP server** | receive-only SMTP is a small state machine; existing crates are unmaintained or relay-oriented; full control over simulation and limits | size ++, a few hundred lines to maintain, covered by end-to-end tests |
| **Hand-written IMAP server** | only the subset test suites and libraries use; no IMAP server crate fits an embedded, SQLite-backed store; reuses the TLS stack and the MIME parser | no new dependency in the binary; checked against `async-imap` in the test suite |
| **`mail-parser`** | robust, zero-dependency RFC 5322/MIME parser (used by Stalwart) | correctness ++ |
| **rustls (ring)** | no OpenSSL, static linking, modern TLS only | size ++, ops ++ |
| **SQLite via sqlx** | embedded, one file, WAL, FTS5 full-text search; async pool; `:memory:` for CI | ops ++, no extra service |
| **Server-Sent Events** instead of WebSockets | one-way updates are all the UI needs; plain HTTP, auto-reconnect, proxy-friendly, no dependency | size ++, simplicity ++ |
| **openidconnect** | security-critical flow (PKCE, nonce, JWKS validation) not worth re-implementing | +~1 MB binary, security ++ |
| **Argon2id / SHA-256** | Argon2 for human passwords and SMTP passwords; SHA-256 of high-entropy random tokens for sessions, API and share tokens | security ++, constant-cost token lookups |
| **Vite + Preact (React API via `preact/compat`) + Tailwind v4** | React ergonomics with a 4 KB runtime; utility CSS purged at build | ~60 KB gzip initial JS, ~9 KB CSS |
| **wouter, i18next, Tabler icons** | 2 KB router; standard i18n; tree-shaken SVG icons | small, standard |
| **No Next.js, no Mantine** | Next.js needs a Node server or brings SSR complexity for a pure SPA; Mantine adds 100 KB+ gzip | handwritten primitives (`<dialog>`, menus, tabs, toasts): ~10 KB |
| **VitePress** for docs | static, fast, Markdown-first, search built in | docs on GitHub Pages |

## Data model

All timestamps are Unix milliseconds; ids are UUIDv7 (time-ordered).

```text
users ─┬─< sessions
       ├─< project_members >─┐
       └─< api_tokens (user)  │
projects ─┬───────────────────┘
          ├─< inboxes ─< messages ─< share_links
          │      └─< imap_folders (uid_validity, uid_next); messages carry folder + uid + IMAP flags
          │      (smtp credentials, recipient patterns, simulation, expires_at)
          ├─< webhooks ─< webhook_deliveries
          └─< api_tokens (project)
messages_fts (FTS5: subject, sender, recipients, body, headers)   audit_log   oidc_states
```

| Table | Key fields |
| --- | --- |
| `users` | email, name, password_hash (Argon2), role (`admin`/`member`), oidc issuer+subject, disabled, ui_mode, locale |
| `sessions` | token_hash (SHA-256), user, expires_at (sliding), user agent, IP |
| `projects` | slug, name, color, retention_hours, max_messages |
| `project_members` | project, user, role (`viewer`/`member`/`admin`) |
| `inboxes` | project, slug, kind (`default`/`standard`/`temporary`), smtp_username, smtp_password_hash, recipient_patterns (JSON), simulation (JSON), expires_at |
| `messages` | project, inbox, indexed headers (subject, from, to/cc/bcc JSON), envelope, snippet, size, attachment_count, has_html, flags, tags, received_at, **raw** (BLOB) |
| `api_tokens` | token_hash, prefix, user and/or project, role cap, expires_at, last_used_at |
| `share_links` | message, token_hash, expires_at |
| `webhooks` | project, inbox?, url, secret, filter (JSON), batch_size, batch_window_ms, payload options |
| `webhook_deliveries` | webhook, message_ids, status, attempts, response, next_attempt_at |
| `audit_log` | actor, action, target, project, IP |

The raw message is the source of truth: bodies, headers and attachments are parsed on demand
(fast with `mail-parser`), so the schema never needs to change to expose a new MIME detail.

### Migrations

`server/migrations/NNNN_name.sql`, embedded in the binary and applied at start-up by
`sqlx::migrate!` inside transactions, tracked in `_sqlx_migrations`. Released migrations are never
edited; every change is a new file. Downgrades are not supported (back up first).

## Authentication strategy

- **Local mode**: no authentication (a synthetic local admin), with a warning when the UI listens
  on a non-loopback address.
- **Staging mode**: session cookie for browsers (`HttpOnly`, `SameSite=Lax`, `Secure` on HTTPS,
  random 256-bit token, hashed at rest, sliding expiry), bearer API tokens for automation, OIDC
  for SSO.
- **CSRF**: cookie-authenticated unsafe requests require the `X-Mailcove-Request` header.
- **Brute force**: per-IP rate limiting on sign-in, constant-cost verification for unknown users,
  SMTP sessions dropped after three failed `AUTH`.
- **Bootstrap**: setup page or `initial_admin_*` settings or `mailcove admin create-user`.

## Multi-project strategy

Every message, inbox, webhook, token and membership belongs to one project. Authorization is
resolved per request into a `Principal` (local, session, user token, project token) and checked
in the handlers through `require_project(project, role)`, which returns `404` for invisible
projects (no existence leak) and `403` for insufficient roles. Tokens can be **scoped** to one
project and **capped** to a role. SMTP credentials belong to inboxes, so a leaked SMTP password
only lets someone add mail to one inbox.

## API strategy

- REST under `/api/v1`, JSON, stable machine error codes (translated by the UI), cursor
  pagination (`<received_at>:<id>`), id-or-slug path parameters.
- Automation endpoints (`wait`, `latest`, `assert`) designed for CI: long-polling woken by the
  event bus, meaningful HTTP status codes (`408`, `417`).
- Realtime via SSE; webhooks for push integrations.
- Versioned path: breaking changes will go to `/api/v2` while `/api/v1` keeps working.

## Docker / GHCR strategy

- Multi-stage Dockerfile: Node builds the UI → Rust cross-compiles a static musl binary with
  `tonistiigi/xx` (no QEMU for arm64) → `FROM scratch`.
- Images: `ghcr.io/ndnci/mailcove` (full) and `ghcr.io/ndnci/mailcove-headless`. GHCR names are
  `ghcr.io/<owner>/<image>` in lowercase; the owner is the `ndnci` organization, and images are
  linked to the repository by the `org.opencontainers.image.source` label.
- Tags: `edge` (main), `X.Y.Z`, `X.Y`, `X`, `latest` (releases), `sha-…`. Provenance and SBOM
  attestations are attached.
- Runs as UID 65532, volume `/data`, built-in `healthcheck` command.

## CI/CD strategy

| Workflow | Trigger | Jobs |
| --- | --- | --- |
| `ci.yml` | PRs, main (code changes) | web lint/typecheck/test/build; Rust fmt, clippy (full and headless), tests; docs build; Docker build + smoke test (SMTP → wait API) for both images; spelling |
| `images.yml` | main (code changes), tags | multi-arch build and push to GHCR |
| `release.yml` | tags `v*` | Linux static binaries (via the Dockerfile), macOS and Windows binaries, checksums, GitHub release with the changelog section |
| `docs.yml` | main (docs changes) | VitePress build and GitHub Pages deployment |

A change that is not code starts no build. Not code: Markdown files, `docs/`, the screenshot
scripts and their workflows, `.github/FUNDING.yml` and the spelling dictionaries (`cspell.json`,
`.cspell/`).

- On a pull request, the `changes` job of `ci.yml` reads the list of changed files. Without code
  in it, the web, server and Docker jobs are skipped, and the documentation is built only when
  `docs/` changed. Spelling and the pull request title are always checked, and the required
  check `CI ok` passes on skipped jobs, so the pull request still merges.
- On `main`, `ci.yml` and `images.yml` ignore these paths: the `edge` image stays on the last
  commit that changed the code. A version tag always publishes its images, whatever it changed.

The list has three copies, to change together: `paths-ignore` in `ci.yml` and in `images.yml`,
and the `not_code` expression of the `changes` job.

## Security

See [Security](./security).

## Risks and mitigations

| Risk | Mitigation |
| --- | --- |
| Malicious HTML/JS in captured mail | never rendered in the app origin: sandboxed iframe + CSP `sandbox`, no scripts; attachments forced to download |
| Accidental exposure of a local-mode instance | warning at start-up; staging mode and compose templates enable auth by default |
| SMTP abuse as an open relay | no outbound path exists; limits on size, recipients, connections |
| SSRF through webhooks | `webhooks.allow_private_networks = false` blocks private targets, checked at save and send time; redirects not followed |
| Database growth | retention per project, max messages cap, temporary inboxes, audit/delivery pruning |
| SQLite write contention | WAL, short transactions, single process; ingestion is a single insert + FTS row |
| Parser edge cases | `mail-parser` fuzzed upstream; raw bytes always kept; unparsable messages still stored as text |
| Long-polling holding connections | 5-minute cap; event-driven wake-ups; HTTP timeout layer |
| OIDC misconfiguration | discovery failure logs an error and disables SSO without blocking password login |
| Supply chain | lockfiles committed, minimal dependency set, `cargo --locked`, provenance + SBOM on images |

## Keeping it light

| Decision | Alternative rejected | Effect |
| --- | --- | --- |
| SQLite only | PostgreSQL support | no second service or dialect; 1 file to back up |
| SSE | WebSocket server | no extra dependency, simpler proxies |
| Preact compat | React 19 | −40 KB gzip |
| Own UI primitives | Mantine | −100 KB+ gzip |
| Lazy-loaded advanced pages | one bundle | simple mode loads ~60 KB gzip; each advanced page 1–3 KB |
| Parse raw on demand | store every MIME part in tables | small schema, lower write cost |
| `FROM scratch` static binary | distro base image | ~11 MB image, minimal attack surface |
| Rustls (ring) | OpenSSL | static linking, no system libraries |

## Benchmarks

The CI smoke test checks the image end to end. For load testing, any SMTP benchmark works, e.g.
[`smtp-source`](https://www.postfix.org/smtp-source.1.html):

```sh
smtp-source -s 20 -m 10000 -l 4096 -f bench@example.com -t sink@example.com 127.0.0.1:1025
```

Watch `/metrics` (`mailcove_messages_received_total`) and container memory; measure search with
`curl -w '%{time_total}' '/api/v1/projects/default/messages?q=…'` on a large dataset.
