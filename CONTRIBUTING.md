# Contributing to Mailcove

Thanks for your interest! Bug reports, ideas, translations, docs and code are all welcome.

## Ground rules

Read [AGENTS.md](AGENTS.md) — it applies to humans and AI assistants alike. In short:

- everything in English: code, comments and documentation (checked by `pnpm spellcheck`, the
  **Spelling** job);
- small, focused commits using [Conventional Commits](https://www.conventionalcommits.org),
  checked by the `commit-msg` hook that `pnpm install` enables and by the **PR title** check;
- **no attribution trailers** in commits or PRs (`Co-Authored-By`, "Generated with …");
- user-facing strings go through i18n;
- justify every new dependency: Mailcove must stay light.

## Setup

Requirements: Node.js 22+ with Corepack, and either Rust stable or Docker.

```sh
corepack enable
pnpm install
make dev        # server on :8025 (HTTP) and :1025 (SMTP)
make web-dev    # UI on :5173 with hot reload
```

`make help` lists all targets. Without a local Rust toolchain, `make rust-*` runs Cargo in a
container built from `infrastructure/dev/rust.Dockerfile`.

## Before opening a pull request

```sh
make fmt rust-lint rust-test
pnpm --filter mailcove-web lint
pnpm --filter mailcove-web typecheck
pnpm --filter mailcove-web test
pnpm --filter mailcove-web build
pnpm --filter mailcove-docs build   # when docs changed
```

- Add or update tests for behaviour changes (end-to-end tests live in `server/src/tests.rs`).
- Database changes need a new migration in `server/migrations/`.
- Update the docs (`docs/`) and `CHANGELOG.md` (Unreleased section).

## Translations

The UI ships in 18 languages. The translations were written with an AI assistant and are not
all reviewed by native speakers yet: fixes to `web/src/locales/<code>.json` are very welcome.
To add a language, copy `en.json` to `<code>.json`, translate the values and register the locale
in `web/src/i18n.ts`. See the [translation guide](https://ndnci.github.io/mailcove/contributing/#translations).

## Reporting security issues

Do not open a public issue; see [SECURITY.md](SECURITY.md).
