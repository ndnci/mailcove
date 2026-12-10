# Simple and advanced modes

The header has a **Simple / Advanced** switch. Your choice is remembered per browser and, when
you are signed in, on your account.

## <Icon name="inbox" /> Simple

The interface of a classic mail catcher: the message list on the left, the selected message on
the right. Search, filters (unread, starred, attachments), HTML/text/headers/source/attachments,
links & codes, share, delete. Nothing else on screen.

It is the default in [local mode](../reference/configuration#mode).

<Screenshot name="simple" alt="Simple mode of Mailcove" caption="Simple mode" />

## <Icon name="sidebar" /> Advanced

Adds a sidebar and the **Quick actions** launcher (<kbd>Ctrl</kbd>/<kbd>⌘</kbd> + <kbd>K</kbd>):

| Page | What for |
| --- | --- |
| Overview | volume, last 24 hours, storage, top senders, per-inbox counts |
| Inboxes | permanent and temporary inboxes, SMTP credentials, recipient patterns, [simulation](./simulation) |
| Automation | ready-to-paste recipes for curl, the CLI, Playwright, GitHub Actions and webhook receivers |
| Webhooks | [webhooks](./webhooks), signing secrets, delivery history and redelivery |
| Compare | [diff two messages](./compare) |
| Settings | name, slug, color, retention, members, project tokens, import and export |
| Projects / Users / Audit log | instance administration |

In advanced mode, message rows also get checkboxes to compare or delete several messages, and
a folder selector appears next to the filters when an [IMAP](./imap) client stored messages
outside `INBOX` (drafts, sent copies).

<Screenshot name="hero" alt="Advanced mode of Mailcove" caption="Advanced mode" />

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| <kbd>/</kbd> | focus the search box |
| <kbd>j</kbd> / <kbd>↓</kbd> | next message |
| <kbd>k</kbd> / <kbd>↑</kbd> | previous message |
| <kbd>Delete</kbd> or <kbd>#</kbd> | delete the open message |
| <kbd>Ctrl</kbd>/<kbd>⌘</kbd> + <kbd>K</kbd> | quick actions (advanced mode) |

## Theme and language

Light, dark or system theme from the header. The interface is available in English, Arabic, Chinese (Simplified), Dutch, French, German, Hindi, Indonesian, Italian, Japanese, Korean, Polish, Portuguese (Brazil), Russian, Spanish, Turkish, Ukrainian and Vietnamese. Mailcove follows the browser language and
remembers the choice made in the language menu of the header; Arabic switches the layout to
right-to-left. See [Contributing](../contributing/#translations) to improve or add a translation.
