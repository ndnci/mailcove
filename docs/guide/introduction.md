# Introduction

Mailcove is an SMTP server that **never delivers mail**. Point your application at it and every
message it sends is captured, stored and shown in a web interface, so you can check content,
layout, headers and attachments without spamming real people.

<script setup>
import { withBase } from 'vitepress'
</script>

<img :src="withBase('/screenshots/presentation.png')" alt="Mailcove in the light and the dark theme">

It is designed for three situations:

| | Local development | Shared staging | CI pipelines |
| --- | --- | --- | --- |
| Start | `docker run` or the binary | Docker / Coolify | Service container |
| Sign-in | <No /> none | <Yes /> accounts, roles, SSO | <Yes /> API tokens |
| SMTP authentication | optional | per-inbox credentials | optional |
| Typical UI | [Simple mode](./ui-modes) | [Advanced mode](./ui-modes) | none (headless image) |

## Why Mailcove

Classic mail catchers (MailHog, Mailpit, MailCatcher…) are great on a laptop. Mailcove keeps that
simplicity and adds what teams and pipelines need:

- <Icon name="shield-lock" /> **Authentication done properly**: a real sign-in page, sessions,
  per-user accounts, project roles (admin, member, viewer), API tokens and OpenID Connect.
- <Icon name="folders" /> **Multi-project isolation**: each project has its own inboxes,
  credentials, webhooks, members and retention.
- <Icon name="clock" /> **Temporary inboxes** for a CI run or a Git branch, deleted automatically.
- <Icon name="robot" /> **Automation first**: wait for emails with a single HTTP call, links and
  one-time codes extracted for you, assertions, a CLI, and signed webhooks that can batch
  "N emails arrived" notifications.
- <Icon name="inbox" /> **IMAP for applications that read mail**: an opt-in [IMAP server](./imap)
  over the captured inboxes, to test help desks, mail clients and AI agents.
- <Icon name="simulate" /> **Failure simulation**: latency, SMTP error codes, disconnects, quotas.
- <Icon name="diff" /> **Email comparison**: diff two messages (fields, headers, text, HTML, links).
- <Icon name="feather" /> **Light**: one static Rust binary with the UI embedded, SQLite storage,
  a ~10 MB container image.

## Screenshots

Real screens of Mailcove in demo mode with fictional data, taken in English by GitHub Actions.
Every screen exists in a light and a dark theme; this page follows the theme you chose for the
documentation. Click a screenshot to open it full size.

<div class="mc-shots">
<Screenshot name="simple" alt="Simple mode in Mailcove" caption="Simple mode" />
<Screenshot name="codes" alt="Links and one-time codes in Mailcove" caption="Links and one-time codes" />
<Screenshot name="quick-actions" alt="Quick actions in Mailcove" caption="Quick actions" />
<Screenshot name="automation" alt="Automation recipes in Mailcove" caption="Automation recipes" />
<Screenshot name="webhooks" alt="Webhooks and deliveries in Mailcove" caption="Webhooks and deliveries" />
<Screenshot name="inboxes" alt="Inboxes and failure simulation in Mailcove" caption="Inboxes and failure simulation" />
<Screenshot name="compare" alt="Email comparison in Mailcove" caption="Email comparison" />
<Screenshot name="hero" alt="Advanced mode in Mailcove" caption="Advanced mode" />
</div>

## How it works

<Flow :steps="['Your app', 'SMTP :1025', 'Routing to a project/inbox', 'SQLite', 'UI · API · SSE · webhooks']" />

1. Your application sends mail over SMTP to Mailcove (port 1025 by default).
2. Mailcove picks the destination inbox from the SMTP credentials, an `X-Mailcove-Inbox` header or
   recipient patterns — otherwise the default inbox of the default project.
3. The message is parsed, indexed for full-text search and stored in SQLite.
4. Connected browsers update instantly (Server-Sent Events), webhooks fire, and test runners
   waiting on the API are released.

Continue with the [installation](./installation).
