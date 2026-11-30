# Quick start

## 1. Start Mailcove

```sh
docker run -d -p 1025:1025 -p 8025:8025 ghcr.io/ndnci/mailcove --demo
```

`--demo` seeds a few realistic messages so you can look around right away.

## 2. Point your application at it

| Setting | Value |
| --- | --- |
| Host | `localhost` (or the container name in Compose) |
| Port | `1025` |
| Encryption | none (STARTTLS optional, see [SMTP](./smtp)) |
| Username / password | anything, or none |

Framework examples:

::: code-group

```ini [Laravel (.env)]
MAIL_MAILER=smtp
MAIL_HOST=localhost
MAIL_PORT=1025
MAIL_ENCRYPTION=null
```

```yaml [Symfony]
# .env
MAILER_DSN=smtp://localhost:1025
```

```js [Node (Nodemailer)]
const transport = nodemailer.createTransport({ host: 'localhost', port: 1025, secure: false })
```

```python [Django]
EMAIL_HOST = "localhost"
EMAIL_PORT = 1025
```

```ruby [Rails]
config.action_mailer.smtp_settings = { address: "localhost", port: 1025 }
```

:::

## 3. Send something

```sh
docker exec <container> /mailcove send --to you@example.com --subject "Hello"
```

The message appears instantly at <http://localhost:8025>, without reloading.

## 4. Use it from a test

```sh
curl "http://localhost:8025/api/v1/projects/default/messages/wait?to=you@example.com&timeout=30s"
```

The call returns as soon as the email arrives, with its body, headers, attachments, links and
one-time codes. Read [Automated tests](./automation) for the full toolbox.

## Next steps

- Share the server with your team: [Staging server](../deploy/staging).
- Split apps and environments: [Projects and inboxes](./projects).
- Push emails to your CI: [Webhooks](./webhooks).
