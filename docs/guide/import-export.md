# Import and export

## Export

- One message: **Download .eml** in the message view, or `GET /api/v1/messages/{id}/raw?download=true`.
- A project: <UiPath :items="['Settings', 'Import & export', 'Export as mbox']" />, or
  `GET /api/v1/projects/{project}/export` — accepts the same filters as the message list, e.g.
  `?q=tag:signup&since=7d`.

The export uses the **mboxrd** format, readable by Thunderbird, Apple Mail, `mutt` and most tools.

## Import

<UiPath :items="['Settings', 'Import & export', 'Import']" /> accepts a `.eml` file or an mbox
archive (from another Mailcove, from Mailpit/MailHog exports or from a mail client).

```sh
curl -X POST "$MAILCOVE_URL/api/v1/projects/shop/import?inbox=default" \
  -H "Authorization: Bearer $MAILCOVE_TOKEN" -H "Content-Type: application/mbox" --data-binary @export.mbox
```

Imported messages are indexed, trigger realtime updates and webhooks like any other message.
