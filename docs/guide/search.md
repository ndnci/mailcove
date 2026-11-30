# Search

The search box (<kbd>/</kbd>) and the `q` API parameter accept free text and operators. Free words
match the subject, sender, recipients, body and headers, with prefix matching (`passw` finds
"password"). Search is backed by SQLite FTS5, so it stays instant on large inboxes.

| Operator | Example | Matches |
| --- | --- | --- |
| `from:` | `from:billing@acme.test` | sender name or address |
| `to:` | `to:"Bob Smith"` | To, Cc, Bcc and envelope recipients |
| `subject:` | `subject:welcome` | subject |
| `body:` | `body:"reset link"` | text body (or text extracted from HTML) |
| `header:` | `header:x-campaign` | any header name or value |
| `tag:` | `tag:signup` | message tags |
| `inbox:` | `inbox:ci-42` | inbox slug |
| `has:` | `has:attachment`, `has:html` | messages with attachments / an HTML part |
| `is:` | `is:unread`, `is:read`, `is:starred` | flags |
| `after:` / `since:` | `after:2026-01-31`, `since:15m` | received at or after a date or duration ago |
| `before:` / `until:` | `before:2026-02-01`, `before:1h` | received before |

Quotes group words: `to:"alice@example.com"`. Operators combine with AND:

```text
invoice from:billing@acme.test has:attachment after:7d
```

The UI also offers one-click filters (unread, starred, attachments) and an inbox selector.

In the API, the same filters are available as dedicated parameters — `to`, `from`, `subject`,
`contains`, `tag`, `inbox`, `since`, `before`, `unread` — and combine with `q`. See the
[REST API](../reference/api#messages).
