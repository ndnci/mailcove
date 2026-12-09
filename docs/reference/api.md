# REST API

Base path: `/api/v1`. JSON in and out, UTF-8, timestamps in RFC 3339 (UTC).

## Authentication

| Caller | How |
| --- | --- |
| Browser | session cookie + `X-Mailcove-Request: 1` header on unsafe methods |
| Scripts, CI | `Authorization: Bearer mc_…` ([API tokens](../guide/authentication#api-tokens)) |
| Local mode | nothing: authentication is disabled |

`{project}` accepts a project **id or slug**; `{inbox}` an inbox id or slug.

## Errors

```json
{ "error": { "code": "inbox.slug_taken", "message": "an inbox with this slug already exists in the project" } }
```

`code` is stable (the UI translates it); `message` is English. Common statuses: `400`, `401`
(`auth.required`), `403` (`auth.forbidden`, `auth.csrf`), `404` (`not_found`), `409` (conflicts),
`417` (failed assertion), `408` (`wait.timeout`), `422` (`validation`), `429` (`auth.rate_limited`).

## System and authentication

| Method | Path | Description |
| --- | --- | --- |
| GET | `/system` | version, mode, auth and SMTP settings (public) |
| POST | `/auth/setup` | create the first admin `{email, name, password}` |
| POST | `/auth/login` | `{email, password}` → session cookie |
| POST | `/auth/logout` | end the session |
| GET | `/auth/me` | current principal and visible projects |
| PATCH | `/auth/me` | `{name, ui_mode, locale}` |
| POST | `/auth/password` | `{current_password, new_password}` |
| GET | `/auth/oidc/login?redirect=/` | start SSO |
| GET | `/auth/oidc/callback` | SSO callback |

## Projects

| Method | Path | Role | Description |
| --- | --- | --- | --- |
| GET | `/projects` | — | visible projects with counts and your role |
| POST | `/projects` | instance admin | `{name, slug?, description?, color?, retention_hours?, max_messages?}` |
| GET | `/projects/{project}` | viewer | details |
| PATCH | `/projects/{project}` | admin | same fields as creation (`null` resets limits to the instance default) |
| DELETE | `/projects/{project}` | instance admin | delete with everything inside |
| GET | `/projects/{project}/stats` | viewer | totals, hourly histogram, top senders, per inbox |
| GET | `/projects/{project}/members` | viewer | members |
| PUT | `/projects/{project}/members/{user id or email}` | admin | `{role}` |
| DELETE | `/projects/{project}/members/{user id}` | admin | remove |
| GET/POST | `/projects/{project}/tokens` | admin | project tokens; POST `{name, role, expires_in_days?}` returns `{token, secret}` |
| DELETE | `/projects/{project}/tokens/{id}` | admin | revoke |

## Inboxes

| Method | Path | Role | Description |
| --- | --- | --- | --- |
| GET | `/projects/{project}/inboxes` | viewer | list with counts |
| POST | `/projects/{project}/inboxes` | admin (member for temporary) | `{name?, slug?, temporary?, ttl?, recipient_patterns?, with_credentials?}` → `{inbox, credentials, smtp}` |
| GET | `/projects/{project}/inboxes/{inbox}` | viewer | details |
| PATCH | `/projects/{project}/inboxes/{inbox}` | admin (member: `ttl` of temporary) | `{name, slug, recipient_patterns, simulation, ttl}` |
| DELETE | `/projects/{project}/inboxes/{inbox}` | admin (member for temporary) | delete with messages |
| POST | `/projects/{project}/inboxes/{inbox}/credentials` | admin (member for temporary) | `{username?, password?}` → `{username, password}` (shown once) |
| DELETE | `/projects/{project}/inboxes/{inbox}/credentials` | admin | remove credentials |

## Messages

| Method | Path | Role | Description |
| --- | --- | --- | --- |
| GET | `/projects/{project}/messages` | viewer | list (filters below) → `{items, total, unread, next_cursor}` |
| DELETE | `/projects/{project}/messages` | member | delete matching messages (all when no filter) → `{deleted}` |
| POST | `/projects/{project}/messages/read` | member | mark all as read (`?inbox=`, `?folder=`) |
| GET | `/projects/{project}/folders` | viewer | [IMAP folders](../guide/imap#folders) holding messages (`?inbox=`) → `[{name, message_count, unread_count}]` |
| GET | `/messages/{id}` | viewer | full message: headers, text, html, attachments, links, codes |
| PATCH | `/messages/{id}` | member | `{is_read?, is_starred?, tags?}` |
| DELETE | `/messages/{id}` | member | delete |
| GET | `/messages/{id}/raw` | viewer | RFC 5322 source (`?download=true` for `.eml`) |
| GET | `/messages/{id}/html` | viewer | sandboxed HTML (`?remote=false` blocks remote content) |
| GET | `/messages/{id}/attachments/{index}` | viewer | download (`?inline=true` for images/PDF) |
| GET | `/messages/{id}/cid/{content-id}` | viewer | inline part |
| GET/POST | `/messages/{id}/shares` | member | share links; POST `{expires_in_hours}` → `{share, url}` |
| DELETE | `/messages/{id}/shares/{share}` | member | revoke |
| GET | `/compare?a={id}&b={id}` | viewer | diff two messages |
| POST | `/projects/{project}/import?inbox=` | member | body: `.eml` (`message/rfc822`) or mbox (`application/mbox`) |
| GET | `/projects/{project}/export` | viewer | mbox of matching messages |

**List filters** (also accepted by `wait`, `latest`, `assert`, `export` and bulk delete):
`q` ([search syntax](../guide/search)), `inbox`, `to`, `from`, `subject`, `contains`, `tag`,
`since`, `before`, `unread`, `limit` (≤ 500), `cursor`, `order=asc`.

## Automation

| Method | Path | Description |
| --- | --- | --- |
| GET | `/projects/{project}/messages/wait` | long-poll until `count` messages match (`timeout`, default 30s, max 5m) — `200` or `408` |
| GET | `/projects/{project}/messages/latest` | newest match (`wait=10s` optional) |
| POST | `/projects/{project}/assert` | `{…filters, count?, min?, max?, body_contains?, min_attachments?, timeout?}` — `200` or `417` |

See [Automated tests](../guide/automation).

## Webhooks

| Method | Path | Description |
| --- | --- | --- |
| GET/POST | `/projects/{project}/webhooks` | list / create `{name, url, inbox_id?, filter, batch_size, batch_window_ms, include_raw, include_attachments, enabled}` |
| GET/PUT/DELETE | `/projects/{project}/webhooks/{id}` | read / replace / delete |
| POST | `/projects/{project}/webhooks/{id}/test` | send a test delivery and return the payload |
| POST | `/projects/{project}/webhooks/{id}/rotate-secret` | new signing secret |
| GET | `/projects/{project}/webhooks/{id}/deliveries` | recent deliveries |
| POST | `/projects/{project}/webhooks/{id}/deliveries/{delivery}/retry` | redeliver |

All webhook routes require the project admin role.

## Users, tokens and audit

| Method | Path | Role | Description |
| --- | --- | --- | --- |
| GET/POST | `/users` | instance admin | list / create `{email, name, password?, role, projects: [{project, role}]}` |
| GET/PATCH/DELETE | `/users/{id}` | instance admin | read / `{name, role, disabled, password}` / delete |
| GET/POST | `/tokens` | signed-in user | personal tokens; POST `{name, project?, role?, expires_in_days?}` |
| DELETE | `/tokens/{id}` | owner | revoke |
| GET | `/audit?limit=&before=` | instance admin | audit log |

## Realtime

`GET /events?project={project}` is a [Server-Sent Events](https://developer.mozilla.org/docs/Web/API/Server-sent_events)
stream. Each `message` event carries JSON:

```json
{ "type": "message_received", "project_id": "…", "inbox_id": "…", "message_id": "…", "data": { "subject": "…" } }
```

Types: `message_received`, `message_updated`, `message_deleted`, `messages_cleared`,
`inbox_changed`, `project_changed`. A `resync` event asks the client to refetch after it fell
behind. Keep-alive comments are sent every 15 seconds.

## Public share links

`GET /share/{token}`, `/share/{token}/html`, `/share/{token}/raw`,
`/share/{token}/attachments/{index}`, `/share/{token}/cid/{cid}` — no authentication, valid until
the link expires.
