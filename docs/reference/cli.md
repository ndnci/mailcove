# CLI

```text
mailcove [--config FILE] [--mode local|staging] [--database PATH] [--http ADDR] [--smtp ADDR] [--imap ADDR] [--demo] [COMMAND]
```

| Command | Description |
| --- | --- |
| `serve` (default) | start the SMTP and HTTP servers |
| `healthcheck [--url]` | exit 0 when `/healthz` answers (Docker `HEALTHCHECK`) |
| `wait` | wait for matching messages and print them as JSON (exit 1 on timeout) |
| `latest` | print the newest matching message |
| `send` | send a test message over SMTP |
| `admin create-user` | create a user directly in the database |
| `admin reset-password` | set a password and sign the user out everywhere |
| `admin create-token` | create a project token and print its secret |
| `config` | print the effective configuration (secrets redacted) |

## `wait` / `latest`

| Option | Env | Default |
| --- | --- | --- |
| `--url` | `MAILCOVE_URL` | `http://127.0.0.1:8025` |
| `--token` | `MAILCOVE_TOKEN` | — |
| `--project`, `-p` | `MAILCOVE_PROJECT` | `default` |
| `--to`, `--from`, `--subject`, `--contains`, `--inbox`, `--since`, `--query/-q` | | filters |
| `--count` (`wait`) | | `1` |
| `--timeout` | | `30s` |
| `--field` | | print only `subject`, `text`, `html`, `link`, `links`, `code`, `codes` or `id` |

```sh
LINK=$(mailcove wait --to "$EMAIL" --subject "Confirm" --field link)
```

## `send`

```sh
mailcove send --smtp localhost:1025 --from app@example.com --to a@example.com --to b@example.com \
  --subject "Invoice" --body "See attachment" --html "<p>See attachment</p>" --attach invoice.pdf \
  --header "X-Mailcove-Inbox: billing" --user shop --password "$MAILCOVE_SMTP_PASSWORD"
```

## `admin`

These commands open the database configured for the server; they work while it runs (SQLite
WAL), for example with `docker exec`:

```sh
docker exec mailcove /mailcove admin create-user --email ops@example.com --role admin --password '…'
docker exec mailcove /mailcove admin create-token --project shop --name ci --role member
```
