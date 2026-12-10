# Automated tests

Mailcove is built so that tests never have to scrape a web UI. Four tools, from simplest to
most powerful:

| Tool | Use it when |
| --- | --- |
| [`wait` endpoint](#wait-for-emails) | a test triggers an email and needs it (most cases) |
| [`latest` endpoint](#latest-message) | you only need the newest matching message |
| [`assert` endpoint](#assertions) | a CI step must fail when expectations are not met |
| [Webhooks](./webhooks) | something must be *notified* (CI bot, chat, test orchestrator) |

All of them return full messages: subject, addresses, text, HTML, headers, attachments, and the
extracted `links` and `codes`.

In advanced mode, <Icon name="bolt" /> **Quick actions** › **Automation recipes** shows
ready-to-copy snippets for curl, the CLI, Playwright and GitHub Actions.

<Screenshot name="automation" alt="Automation recipes in Mailcove" caption="Automation recipes" />

## Wait for emails

```http
GET /api/v1/projects/{project}/messages/wait?to=alice@example.com&subject=Welcome&count=1&timeout=30s
```

The request is held open until `count` messages match (or `timeout`, max 5 minutes). Mailcove
wakes it up on every new message — no polling loop in your test, no fixed `sleep`.

- `200` with `{ matched: true, messages: [...] }`;
- `408` with `{ matched: false, total, error: { code: "wait.timeout" } }` on timeout.

Filters: `to`, `from`, `subject`, `contains` (body), `tag`, `inbox`, `q` (full
[search syntax](./search)), `since` (timestamp, date or duration such as `2m`).

```json
{
  "matched": true,
  "expected": 1,
  "total": 1,
  "messages": [
    {
      "id": "01a22d11-…",
      "subject": "Welcome to Acme",
      "from": { "name": "Acme", "address": "hello@acme.test" },
      "to": [{ "name": "", "address": "alice@example.com" }],
      "text": "Confirm your email: https://shop.acme.test/confirm?token=f3a9c1",
      "html": "<div>…</div>",
      "headers": [{ "name": "Subject", "value": "Welcome to Acme" }],
      "attachments": [{ "index": 0, "filename": "terms.pdf", "content_type": "application/pdf", "size": 48210, "url": "…/attachments/0" }],
      "links": ["https://shop.acme.test/confirm?token=f3a9c1"],
      "codes": [],
      "received_at": "2026-11-30T15:27:16.694Z",
      "urls": { "raw": "…/raw", "html": "…/html", "ui": "…/messages/01a22d11-…" }
    }
  ]
}
```

::: tip Make tests independent
Use a **unique recipient per test** (`user-${Date.now()}@example.com`) and filter on it. Parallel
tests then never see each other's mail, and you never need to clean the inbox between tests.
Alternatively pass `since=<timestamp taken before the action>`.
:::

## Latest message

```http
GET /api/v1/projects/{project}/messages/latest?to=bob@example.com&wait=10s
```

Returns the newest matching message (`404` if none). With `wait`, waits for a first match.

## Assertions

```http
POST /api/v1/projects/{project}/assert
Content-Type: application/json

{ "to": "billing@example.com", "subject": "Invoice", "since": "5m", "count": 1, "min_attachments": 1, "timeout": "20s" }
```

`200 { "passed": true }` or **`417 Expectation Failed`** with the list of failures. Criteria:
`count` (exact), `min`, `max`, `body_contains`, `min_attachments`, plus all message filters.
With `curl -f` a failed assertion fails the CI step by itself.

## The CLI

The `mailcove` binary is also a test client (`MAILCOVE_URL`, `MAILCOVE_TOKEN`, `MAILCOVE_PROJECT`):

```sh
mailcove wait --to alice@example.com --subject "Sign in" --timeout 30s --field link   # prints the magic link
mailcove latest --to bob@example.com --field code                                     # prints the OTP
mailcove send --to qa@example.com --subject "Hello" --attach ./invoice.pdf           # sends a test email
```

`wait` exits with code `1` on timeout. `--field` prints `subject`, `text`, `html`, `link`, `links`,
`code`, `codes` or `id` of the first message.

## Playwright

```ts
import { test, expect } from '@playwright/test'

const MAILCOVE = 'http://localhost:8025/api/v1/projects/default'

async function waitForEmail(query: Record<string, string>) {
  const res = await fetch(`${MAILCOVE}/messages/wait?${new URLSearchParams({ timeout: '30s', ...query })}`)
  expect(res.ok).toBeTruthy()
  return (await res.json()).messages[0]
}

test('password reset', async ({ page }) => {
  const email = `user-${Date.now()}@example.com`
  // … create the user and request a reset …
  const message = await waitForEmail({ to: email, subject: 'Reset' })
  await page.goto(message.links[0])
  await expect(page.getByLabel('New password')).toBeVisible()
})
```

Cypress, Selenium, Jest, PHPUnit, pytest… work the same way: one HTTP call.

## GitHub Actions

```yaml
jobs:
  e2e:
    runs-on: ubuntu-latest
    services:
      mailcove:
        image: ghcr.io/ndnci/mailcove-headless:latest
        ports: ["1025:1025", "8025:8025"]
        options: --health-cmd "/mailcove healthcheck" --health-interval 2s --health-retries 15
    steps:
      - uses: actions/checkout@v4
      - run: npm ci && npx playwright test
        env:
          SMTP_HOST: localhost
          SMTP_PORT: 1025
          MAILCOVE_URL: http://localhost:8025
```

GitLab CI is identical with `services: [{ name: ghcr.io/ndnci/mailcove-headless, alias: mailcove }]`.

## Against a shared staging server

1. Create a project token (role *member*) and store it as a CI secret.
2. At the start of the pipeline, create a [temporary inbox](./projects#temporary-inboxes) with
   credentials and a recipient pattern unique to the run.
3. Configure the application under test with those credentials, run the tests, filter by the
   inbox (`inbox=<slug>`).
4. The inbox deletes itself when it expires.

## Routing tips

- `X-Mailcove-Inbox: <slug>` on outgoing mail routes it to an inbox without changing credentials.
- `X-Tags: signup, welcome` tags messages; filter with `tag=signup`.
