# CLAUDE.md

Read and follow [AGENTS.md](AGENTS.md) — it is the single source of truth for every agent working
on this repository. Key reminders:

- Everything in English (code, comments, docs, commit messages).
- Commit progressively; **never** add `Co-Authored-By` or any attribution trailer to commits or PRs.
- Never commit or push to `main`: work on a branch, open a pull request and enable squash auto-merge.
- i18n via `i18next` / `react-i18next` (web); the server returns stable error codes. 18 UI locales ship
  (`web/src/locales/`); every new key goes into all of them (tests enforce it).
- Rust is built in Docker when no local toolchain is present: `make rust-check`.

@AGENTS.md
