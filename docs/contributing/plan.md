# Implementation plan

The plan used to build Mailcove, kept as a map of the code base. Every task is implemented; the
acceptance criteria are covered by tests or CI checks where noted.

| # | Task | Objective | Files | Depends on | Acceptance criteria |
| --- | --- | --- | --- | --- | --- |
| 1 | Repository rules | contributor and agent rules, license, editor settings | `AGENTS.md`, `CLAUDE.md`, `.claude/settings.json`, `LICENSE`, `.editorconfig` | — | rules state English-only, progressive commits, no attribution trailers |
| 2 | Configuration | defaults → TOML → env → flags, local/staging profiles | `server/src/config.rs`, `mailcove.example.toml` | 1 | `mailcove config` prints merged config; unit tests on mode defaults |
| 3 | Storage | SQLite pool (WAL, `:memory:`), migrations, FTS5 | `server/src/db.rs`, `server/migrations/0001_initial.sql` | 2 | migrations apply on start; in-memory pool in tests |
| 4 | MIME core | index fields, details, links, OTP codes, HTML→text | `server/src/mail/parse.rs` | — | unit tests on sample messages |
| 5 | Search language | operators → FTS5 + SQL filters, injection-safe | `server/src/mail/search.rs`, `store/messages.rs` | 3, 4 | tests: operators, prefix match, injection neutralized |
| 6 | Domain store | projects, inboxes, messages, users, tokens, shares, webhooks, audit | `server/src/store/*` | 3 | insert/search/paginate/delete test |
| 7 | Authorization | principals, project roles, token scope and cap | `server/src/authz.rs` | 6 | scoped token cannot see other projects (test) |
| 8 | SMTP server | ESMTP, PIPELINING, SIZE, STARTTLS/SMTPS, AUTH PLAIN/LOGIN, limits | `server/src/smtp/*` | 2 | end-to-end tests send real sessions; wrong password rejected |
| 9 | Routing & ingestion | credentials → header → patterns → default; cap; events | `server/src/ingest.rs` | 6, 8 | temporary inbox receives by pattern and by credentials (test) |
| 10 | Simulation | latency, reject rate/code, disconnects, quotas, size, recipient rules | `smtp/session.rs`, `store/inboxes.rs` | 8 | 100 % reject rate returns the configured code (test) |
| 11 | Sessions & tokens | Argon2, cookie sessions, CSRF header, bearer tokens, rate limit | `server/src/auth/mod.rs`, `state.rs` | 6, 7 | staging test: 401, setup, cookie flags, CSRF 403, token scope |
| 12 | OIDC | code flow + PKCE + nonce, user linking, admin mapping | `server/src/auth/oidc.rs`, `api/auth.rs` | 11 | configuration validated; discovery failure does not block start-up |
| 13 | REST API | projects, members, inboxes, credentials, messages, raw/html/attachments, shares, compare, import/export, users, tokens, audit, stats | `server/src/api/*` | 6–11 | integration tests; documented in the API reference |
| 14 | Automation API | wait (long-poll), latest, assert | `server/src/api/automation.rs` | 13 | wait returns the message with codes and links (test); assert answers 417 (test) |
| 15 | Realtime | event bus + SSE with per-project filtering | `events.rs`, `api/events.rs` | 13 | UI updates without reload |
| 16 | Webhooks | filters, batches, HMAC signature, retries, delivery log, SSRF guard | `webhooks.rs`, `store/webhooks.rs`, `api/webhooks.rs` | 15 | signed payload received by a local receiver (test); private ranges blocked (test) |
| 17 | Retention | per-project hours and caps, temporary inbox expiry, cleanup | `retention.rs` | 6 | prune test; expired inboxes removed |
| 18 | Compare | field, header, text and HTML diffs | `mail/compare.rs` | 4 | unit test |
| 19 | CLI | serve, wait, latest, send, admin, healthcheck, config | `cli.rs`, `smtp/client.rs` | 13, 14 | Docker HEALTHCHECK and CI smoke test use it |
| 20 | Demo data | realistic projects and messages | `demo.rs` | 9 | `--demo` seeds once |
| 21 | Web foundation | Vite, Preact compat, Tailwind tokens, API client, query cache, i18n | `web/*`, `web/src/lib/*` | 13 | typecheck, lint, i18n key test, build under 70 KB gzip |
| 22 | UI shell | header, project switcher, simple/advanced toggle, theme, quick actions, sidebar | `components/layout`, `components/quick-actions` | 21 | modes persist per user; Ctrl+K opens actions |
| 23 | Inbox UI | list, search, filters, keyboard, selection, message view, sandboxed preview, share | `pages/inbox.tsx`, `components/message/*` | 22 | live updates; HTML never in app origin |
| 24 | Advanced UI | overview, inboxes & simulation, webhooks, automation recipes, compare, settings, users, audit, account | `pages/*` | 22 | lazy-loaded chunks |
| 25 | Auth UI | login, SSO button, first-run setup, share page | `pages/login.tsx`, `setup.tsx`, `share.tsx` | 21 | redirects on 401 |
| 26 | Docker | full/headless/binaries targets, scratch, non-root, healthcheck | `Dockerfile` | 19, 21 | image ~11 MB; smoke test passes |
| 27 | Deployment | local compose, staging compose, Coolify template | `docker-compose.yml`, `deploy/*` | 26 | documented in Deploy |
| 28 | CI/CD | CI, GHCR images, releases, docs | `.github/workflows/*` | 26 | all workflows green on main |
| 29 | Documentation | VitePress site with Tabler icons | `docs/*` | — | builds in CI, deployed to Pages |
| 30 | Open-source files | README, CONTRIBUTING, CHANGELOG, SECURITY, templates | root, `.github/` | — | present and linked |
