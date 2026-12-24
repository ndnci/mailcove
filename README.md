<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.png">
    <img src="assets/logo.png" alt="Mailcove" width="420">
  </picture>
</p>

<p align="center">
  <strong>Catch, inspect and test every email your apps send.</strong><br>
  A tiny SMTP capture server with a modern UI — for your laptop, your staging servers and your CI.
</p>

<p align="center">
  <a href="https://github.com/ndnci/mailcove/actions/workflows/ci.yml"><img src="https://github.com/ndnci/mailcove/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/ndnci/mailcove/pkgs/container/mailcove"><img src="https://img.shields.io/badge/ghcr.io-ndnci%2Fmailcove-1565d8" alt="Docker image"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-1565d8" alt="MIT license"></a>
  <a href="https://ndnci.github.io/mailcove/"><img src="https://img.shields.io/badge/docs-ndnci.github.io%2Fmailcove-1565d8" alt="Documentation"></a>
</p>

<p align="center">
  <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/presentation.png"><img src="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/presentation.png" alt="Mailcove in light and dark mode" width="100%"></a>
</p>

---

Mailcove is an SMTP server that **never delivers mail**: point your application at it and every
message is captured and shown in a web interface. It keeps the simplicity of classic mail catchers
and adds what teams and pipelines need — real authentication, projects, temporary inboxes, an
automation API, webhooks and failure simulation — in a single ~11 MB image that idles at a few MB
of RAM.

## Quick start

```sh
docker run -d -p 1025:1025 -p 8025:8025 -v mailcove-data:/data ghcr.io/ndnci/mailcove
```

Send mail to `localhost:1025`, open <http://localhost:8025>. Add `--demo` to start with sample
messages.

## Features

- **Fast, modern inbox** — realtime updates, full-text search with operators (`from:`, `to:`,
  `has:attachment`, `is:unread`, `after:7d`…), sandboxed HTML preview at desktop/tablet/mobile
  widths, text, headers, source, attachments, keyboard shortcuts, light and dark themes.
- **Simple or advanced** — a Mailpit-like inbox, or an advanced mode with quick actions (Ctrl+K),
  statistics, inbox management, webhooks, automation recipes and comparison.
- **Authentication done right** — sign-in page, user accounts, project roles (admin, member,
  viewer), personal and project API tokens, OpenID Connect SSO, audit log.
- **Projects and inboxes** — isolated projects with per-inbox SMTP credentials, recipient
  routing patterns and **temporary inboxes** that delete themselves (CI runs, branches).
- **Built for automated tests** — `wait` for emails with one HTTP call (no polling), links and
  one-time codes extracted for you, `assert` endpoint failing with `417`, a CLI
  (`mailcove wait --to … --field link`), Playwright and GitHub Actions recipes.
- **IMAP for apps that read mail** — opt-in IMAP server over the captured inboxes (search,
  read, flags, drafts, `IDLE`) to test help desks, mail clients and AI agents. Nothing is ever
  sent onwards.
- **Webhooks** — every matching email pushed to your URL with all its details and attachments,
  one by one or in batches ("notify me when 3 emails arrived"), HMAC-signed, with retries.
- **Failure simulation** — latency, SMTP error codes, dropped connections, quotas, size limits,
  rejected recipients.
- **Email comparison** — diff fields, headers, text, HTML and links of two messages.
- **Sharing, retention, import/export** — expiring public links, per-project retention and caps,
  `.eml` and mbox import/export.
- **Light and easy to run** — one static Rust binary with the UI embedded, SQLite (file or
  in-memory), `FROM scratch` multi-arch images, Prometheus metrics, health checks.

## Screenshots

Real screens of Mailcove in demo mode with fictional data, taken in English by GitHub Actions.
They follow your GitHub theme (light or dark). Click one to open it full size.

<table>
  <tr>
    <td width="50%"><a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/simple-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/simple-dark.png"><img src="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/simple-light.png" alt="Simple mode"></picture></a><p align="center"><sub><b>Simple mode</b> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/simple-light.png">light</a> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/simple-dark.png">dark</a></sub></p></td>
    <td width="50%"><a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/codes-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/codes-dark.png"><img src="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/codes-light.png" alt="Links and one-time codes"></picture></a><p align="center"><sub><b>Links and one-time codes</b> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/codes-light.png">light</a> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/codes-dark.png">dark</a></sub></p></td>
  </tr>
  <tr>
    <td width="50%"><a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/quick-actions-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/quick-actions-dark.png"><img src="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/quick-actions-light.png" alt="Quick actions"></picture></a><p align="center"><sub><b>Quick actions</b> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/quick-actions-light.png">light</a> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/quick-actions-dark.png">dark</a></sub></p></td>
    <td width="50%"><a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/automation-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/automation-dark.png"><img src="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/automation-light.png" alt="Automation recipes"></picture></a><p align="center"><sub><b>Automation recipes</b> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/automation-light.png">light</a> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/automation-dark.png">dark</a></sub></p></td>
  </tr>
  <tr>
    <td width="50%"><a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/webhooks-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/webhooks-dark.png"><img src="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/webhooks-light.png" alt="Webhooks and deliveries"></picture></a><p align="center"><sub><b>Webhooks and deliveries</b> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/webhooks-light.png">light</a> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/webhooks-dark.png">dark</a></sub></p></td>
    <td width="50%"><a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/inboxes-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/inboxes-dark.png"><img src="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/inboxes-light.png" alt="Inboxes and failure simulation"></picture></a><p align="center"><sub><b>Inboxes and failure simulation</b> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/inboxes-light.png">light</a> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/inboxes-dark.png">dark</a></sub></p></td>
  </tr>
  <tr>
    <td width="50%"><a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/compare-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/compare-dark.png"><img src="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/compare-light.png" alt="Email comparison"></picture></a><p align="center"><sub><b>Email comparison</b> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/compare-light.png">light</a> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/compare-dark.png">dark</a></sub></p></td>
    <td width="50%"><a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/hero-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/hero-dark.png"><img src="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/hero-light.png" alt="Advanced mode"></picture></a><p align="center"><sub><b>Advanced mode</b> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/hero-light.png">light</a> · <a href="https://raw.githubusercontent.com/ndnci/mailcove/screenshots/current/hero-dark.png">dark</a></sub></p></td>
  </tr>
</table>

## Images

| Image | Contents |
| --- | --- |
| `ghcr.io/ndnci/mailcove` | SMTP + API + web UI (+ IMAP when enabled) |
| `ghcr.io/ndnci/mailcove-headless` | SMTP + API (+ IMAP when enabled), for CI service containers |

`linux/amd64` and `linux/arm64`; tags `latest`, `X`, `X.Y`, `X.Y.Z`, `edge`. Binaries for Linux,
macOS and Windows are attached to each [release](https://github.com/ndnci/mailcove/releases).

## Use it in tests

```sh
# Wait up to 30 s for the email and print its magic link
curl -fsS "http://localhost:8025/api/v1/projects/default/messages/wait?to=alice@example.com&timeout=30s" \
  | jq -r '.messages[0].links[0]'
```

```yaml
# GitHub Actions
services:
  mailcove:
    image: ghcr.io/ndnci/mailcove-headless:latest
    ports: ["1025:1025", "8025:8025"]
```

See [Automated tests](https://ndnci.github.io/mailcove/guide/automation) and
[Webhooks](https://ndnci.github.io/mailcove/guide/webhooks).

## Local and staging

| | `local` (default) | `staging` |
| --- | --- | --- |
| Sign-in | none | required (password and/or SSO) |
| SMTP auth | optional | required, per-inbox credentials |
| Default UI | simple | as chosen per user |

```sh
docker compose up -d                                                   # local
docker compose -f deploy/docker-compose.staging.yml --env-file deploy/.env up -d   # staging
```

A ready-to-paste [Coolify template](deploy/coolify/docker-compose.yml) is included. All settings
can be given in [`mailcove.toml`](mailcove.example.toml), as `MAILCOVE_*` environment variables or
as flags — see the [configuration reference](https://ndnci.github.io/mailcove/reference/configuration).

## Documentation

**<https://ndnci.github.io/mailcove/>** — guides, deployment, REST API, CLI, architecture and
security.

## Development

```sh
pnpm install
make dev        # server (Cargo, or Cargo in Docker when not installed)
make web-dev    # UI with hot reload on :5173
make rust-test
```

See [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md).

## Sponsor

[GitHub Sponsors](https://github.com/sponsors/ndnci): give once or every month to NDNCI, the
organization that makes Mailcove.

## License

[MIT](LICENSE)
