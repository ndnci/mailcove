# Reading mail over IMAP

Some applications do not only send email: they **read** a mailbox. Help desks turning emails into
tickets, CRMs, mail clients, AI agents that search an inbox and keep drafts. Mailcove has an IMAP
server so you can test them against the mail it captured, with the same UI and API to see what
happened.

IMAP is **off by default**. Nothing changes for you until you turn it on.

::: tip Scope
This is IMAP **for automated tests and development**: the commands applications and libraries
use, checked with `async-imap` (Rust), `imaplib` (Python) and `curl`. It is not meant to back a
desktop mail client day to day, and Mailcove still **never sends mail anywhere**.
:::

## Turn it on

```sh
mailcove --imap 0.0.0.0:1143
# or
MAILCOVE_IMAP__LISTEN=0.0.0.0:1143
```

```sh
docker run -d -p 1025:1025 -p 1143:1143 -p 8025:8025 \
  -e MAILCOVE_IMAP__LISTEN=0.0.0.0:1143 ghcr.io/ndnci/mailcove
```

TLS follows the [`[smtp]` settings](../reference/configuration#smtp): with `smtp.tls = true`
the server offers STARTTLS, and `imap.tls_listen` adds an implicit-TLS (IMAPS) port. See
[`[imap]`](../reference/configuration#imap).

## Sign in

An IMAP account is **one inbox**.

| Instance | Username | Password |
| --- | --- | --- |
| Any | the inbox [SMTP username](./projects#inboxes) | the inbox SMTP password |
| `local` mode, inbox without credentials | the inbox slug: `default`, or `project/inbox` | anything |

So on a laptop, this lists the captured mail without any setup:

```sh
curl "imap://default:x@localhost:1143/INBOX;UID=1"
```

For tests, create a [temporary inbox](./projects#temporary-inboxes) with credentials per run
and use them for both SMTP and IMAP. With `smtp.allow_insecure_auth = false`, signing in needs
TLS.

::: warning Credentials now read mail too
Without IMAP, the SMTP credentials of an inbox only let an application hand mail to Mailcove.
With IMAP on, the same credentials can **read, flag and delete** the mail of that inbox. On a
shared server, give each application its own inbox and treat these credentials like any other
secret.
:::

::: info Mail lands in the inbox that sent it
Mailcove files a message under the inbox whose SMTP credentials sent it (or the one picked by
`X-Mailcove-Inbox` or a recipient pattern), not under each recipient. A test that sends with an
inbox credentials reads the message back from the same inbox. To play a message arriving from
outside, send it without authentication to an address matched by the inbox
[recipient patterns](./projects#recipient-patterns).
:::

## Folders

| Folder | Content |
| --- | --- |
| `INBOX` | the captured mail: exactly what the UI and the API show |
| `Drafts` (`\Drafts`), `Sent` (`\Sent`) | always there, empty until a client stores something |
| any other | created by the client with `CREATE` |

Folders other than `INBOX` only contain what an IMAP client put there with `APPEND`, `COPY` or
`MOVE`. Mailcove does not copy outgoing mail to `Sent` by itself.

**Only `INBOX` is "received mail".** A message stored in another folder triggers no
[webhook](./webhooks), does not wake `wait` / `latest` / `assert`, and does not appear in the
default lists. To look at it:

- in the UI, [advanced mode](./ui-modes) shows a folder selector next to the filters as soon as
  a folder other than `INBOX` holds a message;
- with the API, add `folder=Drafts` to `GET /api/v1/projects/{project}/messages`, and list the
  folders with `GET /api/v1/projects/{project}/folders`.

Retention and the per-project message cap apply to every folder.

## Flags

| IMAP | Mailcove |
| --- | --- |
| `\Seen` | read |
| `\Flagged` | starred |
| keywords | [tags](./messages) |
| `\Answered`, `\Draft`, `\Deleted` | kept for IMAP clients |

Changes go both ways and live: a message marked read over IMAP is read in the UI, and a message
deleted in the UI is reported to connected clients (`EXPUNGE`), including during `IDLE`.
`BODY.PEEK[...]` reads without marking the message read.

## Supported commands

| | |
| --- | --- |
| Session | `CAPABILITY`, `NOOP`, `LOGOUT`, `ID`, `STARTTLS`, `LOGIN`, `AUTHENTICATE PLAIN` |
| Folders | `LIST`, `LSUB`, `STATUS`, `SELECT`, `EXAMINE`, `CREATE`, `DELETE`, `RENAME`, `SUBSCRIBE`, `UNSUBSCRIBE`, `NAMESPACE` |
| Messages | `FETCH`, `SEARCH`, `STORE`, `COPY`, `MOVE`, `EXPUNGE`, `APPEND`, `CLOSE`, `UNSELECT`, `CHECK`, and their `UID` forms |
| Push | `IDLE` |
| Extensions | `LITERAL+`, `SASL-IR`, `UIDPLUS`, `MOVE`, `SPECIAL-USE`, `UNSELECT`, `NAMESPACE`, `ID`, `IDLE` |

- `FETCH`: `FLAGS`, `UID`, `INTERNALDATE`, `RFC822.SIZE`, `ENVELOPE`, `BODYSTRUCTURE`, `BODY`,
  `RFC822[.HEADER|.TEXT]`, `BODY[...]` and `BODY.PEEK[...]` with `HEADER`, `HEADER.FIELDS`,
  `TEXT`, MIME part numbers and `<start.length>`.
- `SEARCH`: flags, `FROM`, `TO`, `CC`, `BCC`, `SUBJECT`, `BODY`, `TEXT`, `HEADER`, `KEYWORD`,
  `SINCE` / `BEFORE` / `ON`, `SENTSINCE` / `SENTBEFORE` / `SENTON`, `LARGER`, `SMALLER`, `UID`,
  sequence sets, `NOT`, `OR`, parentheses, `CHARSET UTF-8`. Text keys are case-insensitive
  substring matches.

Not supported: `CONDSTORE` / `QRESYNC`, `SORT` / `THREAD`, quotas, ACLs, folder hierarchies
(folder names are flat), OAuth sign-in.

## Examples

```python
import imaplib

imap = imaplib.IMAP4("localhost", 1143)
imap.login(username, password)            # the inbox SMTP credentials
imap.select("INBOX", readonly=True)
_, data = imap.uid("search", None, 'SUBJECT "Reset your password" UNSEEN')
uid = data[0].split()[-1]
_, data = imap.uid("fetch", uid, "(BODY.PEEK[])")
raw_message = data[0][1]
```

```rust
// async-imap
let mut client = async_imap::Client::new(tcp);
client.read_response().await?;                       // greeting
let mut session = client.login(user, password).await.map_err(|(e, _)| e)?;
session.append("Drafts", Some("(\\Draft \\Seen)"), None, draft).await?;
session.examine("Drafts").await?;
let found = session.uid_search("HEADER X-My-Key \"k-7\"").await?;
```

In a test, combine both sides: let your application store its draft over IMAP, then check it
with `GET /api/v1/projects/default/messages?folder=Drafts`.
