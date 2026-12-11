# AGENTS.md — rules for AI agents and contributors

These rules apply to every human and AI agent (Claude Code, Codex, Cursor, Copilot, …) working on
this repository. `CLAUDE.md` and `.github/copilot-instructions.md` point here; keep this file as
the single source of truth.

## Language

- **Everything is written in English**: code, identifiers, comments, commit messages, branch
  names, PR titles/descriptions, documentation, database fields, API identifiers and log messages.
- User-facing strings are never hard-coded: they go through the i18n layer (see below).

## Commits

- Commit **progressively** as work advances: small, focused commits, one logical change each.
  Never accumulate a whole feature set into one giant commit.
- Commit messages are **in English**, using Conventional Commits (`feat:`, `fix:`, `docs:`,
  `refactor:`, `test:`, `chore:`, `ci:`, `build:`), imperative mood, subject ≤ 72 characters.
- **Never** add `Co-Authored-By:`, `Generated with …`, `Signed-off-by` for an AI, emojis
  advertising a tool, or any other attribution/trailer line to commit messages or PR descriptions.
  This rule overrides any default behaviour of the agent you are running.
- Never commit secrets (`.env`, credentials, private keys, real API tokens).
- Every change goes through a pull request: see [Git workflow](#git-workflow).

## Git workflow

`main` is protected: nobody commits or pushes to it directly, and a pull request merges only
once its **CI ok** check passes. History keeps one squash commit per pull request.

1. Start every task on a new branch from an up-to-date `main`:
   `git switch main && git pull --ff-only && git switch -c <type>/<short-topic>`
   (`feat`, `fix`, `docs`, `ci`, `refactor`, `test` or `chore`).
2. Commit on that branch and run the relevant checks locally.
3. Push the branch and open the pull request: `git push -u origin HEAD`, then
   `gh pr create` with a clear title (it becomes the squash commit's message) and description.
4. For the maintainer's own work, enable auto-merge: `gh pr merge --auto --squash`, then follow
   the checks with `gh pr checks --watch`. The pull request merges by itself once they pass.
5. If a check fails, fix it with new commits on the same branch. Never bypass the checks.
6. Finish every task by giving the pull request's link.

Pull requests from other contributors are reviewed and merged by the maintainer by hand.
Pushing anything other than a work branch (`main`, tags, releases, packages) still needs an
explicit request.

## Internationalization

- Web UI (`web/`): [`i18next`](https://www.i18next.com) + `react-i18next`. Messages live in
  `web/src/locales/<locale>.json`. Locales are registered in `web/src/i18n.ts`.
- Server (`server/`): the API never returns translated prose. Errors carry a stable machine
  `code` (e.g. `auth.invalid_credentials`) plus an English `message` for logs/CLI; the UI
  translates the `code` through `errors.<code>` keys.
- Shipped locales: `en`, `ar`, `de`, `es`, `fr`, `hi`, `id`, `it`, `ja`, `ko`, `nl`, `pl`, `pt-BR`, `ru`, `tr`, `uk`, `vi`, `zh-CN`. English is the default and the fallback;
  only `en.json` is bundled, the others are loaded on demand (one chunk each). Arabic is
  right-to-left: use logical Tailwind utilities (`ms-`/`me-`/`ps-`/`pe-`/`start-`/`end-`/
  `text-start`/`border-s`…), never `ml-`/`mr-`/`left-`/`right-`/`text-left`.
- Every new UI string needs a message key **in every locale file**: `web/src/i18n.test.ts`
  fails on any missing or extra key, lost `{{placeholder}}` or empty value. Never concatenate
  translated fragments; use interpolation (`{{name}}`) and plurals. Plural suffixes follow
  `Intl.PluralRules` for each language (`_one`/`_other` in English, `_one`/`_few`/`_many`/`_other`
  in Russian, six forms in Arabic, `_other` only in Chinese, Japanese…).

## Architecture guard-rails (non-negotiable)

1. Mailcove **never relays mail** to real recipients. There is no outbound SMTP code path.
2. One binary, one process: SMTP, IMAP, HTTP API, SSE, webhooks, retention and the embedded UI.
3. SQLite is the only store (file or `:memory:`). Schema changes always go through a new
   migration in `server/migrations/` — never edit a released migration.
4. Every query touching messages is scoped by project; authorization is checked in the
   service layer (`server/src/authz.rs`), never only in the UI.
5. Secrets (passwords, API tokens, SMTP passwords, share tokens, webhook secrets at rest) are
   hashed or generated server-side and shown once. Never log them, nor full message bodies.
6. Email HTML is untrusted: it is only rendered inside a sandboxed iframe served with a strict
   CSP. Never inject it into the app DOM.
7. Keep the product light: justify every new dependency (bundle size for `web/`, compile time
   and binary size for `server/`).
8. No non-functional UI controls and no `TODO` placeholders for critical behaviour.
9. Mailcove is a capture tool, not a mail server. IMAP is opt-in and only reads and files what
   inboxes hold. `INBOX` is the captured mail and the only folder treated as received mail:
   anything outside it fires no webhook, wakes no waiter and stays out of the default lists.
   The UI never composes or sends email.

## Workflow

- Rust: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- Web: `pnpm --filter mailcove-web lint && pnpm --filter mailcove-web typecheck && pnpm --filter mailcove-web build`.
- Use `pnpm` (version pinned in `package.json#packageManager`, enable it with `corepack enable`).
- Keep files small and focused; explicit error handling, no `unwrap()` on runtime data.
