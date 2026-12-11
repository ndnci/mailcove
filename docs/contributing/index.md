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

The UI uses [i18next](https://www.i18next.com) and ships in English, Arabic, Chinese (Simplified), Dutch, French, German, Hindi, Indonesian, Italian, Japanese, Korean, Polish, Portuguese (Brazil), Russian, Spanish, Turkish, Ukrainian and Vietnamese. Strings live in
`web/src/locales/<code>.json`; `en.json` is the reference and the fallback.

The current translations were written with an AI assistant and have not all been reviewed by
native speakers yet. Corrections are very welcome: edit the value in `web/src/locales/<code>.json`
and open a pull request — no other file needs to change.

To add a language:

1. copy `en.json` to `web/src/locales/<code>.json` and translate the values. Keep the keys and
   placeholders like `{{count}}`; plural keys need the suffixes your language uses
   (`Intl.PluralRules`: e.g. `_one` / `_few` / `_many` / `_other` for Polish);
2. register it in `web/src/i18n.ts` (`LOCALES`, with its native name and `dir`);
3. run `pnpm --filter mailcove-web test`: it checks every key, plural form and placeholder.

When you add a UI string, add it to **every** locale file (an English value is better than a
missing key, but a translation is better still).

Server error messages are not translated: the API returns stable codes (`errors.<code>` keys).

## Screenshots

The screenshots of the README and of this site are taken by GitHub Actions, never on a
developer's machine: the [Screenshots workflow](https://github.com/ndnci/mailcove/actions/workflows/screenshots.yml)
builds the Docker image, starts it in demo mode, sends more fictional mail through the API and
SMTP (`scripts/screenshots/seed.py`) and captures every screen in English, light and dark, with
Playwright (`scripts/screenshots/capture.sh`). "Publish screenshots" then stores them on the
[`screenshots` branch](https://github.com/ndnci/mailcove/tree/screenshots), kept as a single
commit so that the repository's history does not grow with images:

- on a pull request that changes the web UI, its texts, the demo data or the capture scripts,
  `pr-<number>/` gets the captures and the pull request's description shows the screens that are
  new or changed: before, after, and the pixels that differ in red. A change below the noise
  threshold of anti-aliasing is not shown;
- after a merge to `main`, `current/` gets the new images, the presentation image is composed
  again (`scripts/screenshots/presentation.py`) and this site is republished. When the pull
  request's branch was up to date, its captures are reused instead of being taken again.

Nothing is ever committed to `main` by these workflows, and the screenshots check is not
required for a merge. To preview this site with the images, `sh scripts/screenshots/fetch.sh`
copies the current ones into `docs/public/screenshots/` (ignored by Git).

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
