# Development

## Repository layout

```text
.
├── server/                 Rust crate `mailcove` (SMTP, API, auth, webhooks, CLI)
│   ├── migrations/         SQLite migrations (embedded)
│   └── src/                api/ auth/ mail/ smtp/ store/ + core modules
├── web/                    Vite + Preact + Tailwind single-page app (embedded into the binary)
│   └── src/                pages/ components/ lib/ locales/
├── docs/                   this VitePress site
├── deploy/                 staging compose, Coolify template, .env example
├── infrastructure/dev/     toolchain image used by `make rust-*`
├── Dockerfile              full / headless / binaries targets
├── docker-compose.yml      local quick start
├── mailcove.example.toml   annotated configuration
└── AGENTS.md               rules for contributors and AI agents
```

## Prerequisites

- Node.js 22+ with Corepack (`corepack enable`) for the UI and docs.
- Rust stable, **or** only Docker: every `make rust-*` target runs Cargo in a container when
  `cargo` is not installed.

## Everyday commands

```sh
pnpm install
make dev            # server on :8025 / :1025 with ./data/mailcove.db
make web-dev        # Vite on :5173, proxying /api to :8025 (hot reload)
make rust-test      # unit + end-to-end tests (real SMTP sessions, in-memory SQLite)
make rust-lint      # clippy -D warnings
make fmt            # rustfmt
pnpm --filter mailcove-web lint && pnpm --filter mailcove-web typecheck && pnpm --filter mailcove-web test
make docs-dev       # this site on :5174
make docker         # full image
```

Send test mail with `cargo run -- send --to you@example.com` or run the server with `--demo`.

## Conventions

- Everything in English: code, comments, docs, commit messages.
- [Conventional Commits](https://www.conventionalcommits.org) (`feat:`, `fix:`, `docs:`…), small
  focused commits, **no attribution trailers** (`Co-Authored-By`, "Generated with"…).
- Rust: `rustfmt` (max width 140), clippy clean, no `unwrap()` on runtime data, errors carry a
  stable `code`.
- Database changes: a new file in `server/migrations/`, never edit a released one.
- Every dependency must justify its weight (binary size, bundle size).
- Full rules: [AGENTS.md](https://github.com/ndnci/mailcove/blob/main/AGENTS.md).

## Translations

The UI uses [i18next](https://www.i18next.com). All strings live in `web/src/locales/en.json`;
a test fails if a key used in the code is missing.

To add a language:

1. copy `en.json` to `web/src/locales/<code>.json` and translate the values (keep the keys,
   placeholders like `{{count}}` and plural suffixes `_one` / `_other`);
2. register it in `web/src/i18n.ts` (`LOCALES`);
3. the language menu appears automatically once more than one locale exists.

Server error messages are not translated: the API returns stable codes (`errors.<code>` keys).

## Tests

| Layer | Where | What |
| --- | --- | --- |
| Rust unit | next to the code (`#[cfg(test)]`) | parsing, search, links/codes, diff, mbox, glob, roles, limiter, SSRF ranges, webhook filters |
| Rust end-to-end | `server/src/tests.rs` | real SMTP client → server → wait API → signed webhook; temporary inbox routing; simulation; staging auth, CSRF, scoped tokens |
| Web | `web/src/*.test.ts` | i18n key coverage |
| Docker | CI smoke test | image starts, accepts mail, API returns it |

## Releasing

1. Update `CHANGELOG.md` and the version in `Cargo.toml` (`[workspace.package]`).
2. Commit, tag `vX.Y.Z`, push the tag.
3. GitHub Actions publish the images to GHCR and the binaries to a GitHub release.
