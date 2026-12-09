# Configuration

Configuration is read in this order, each source overriding the previous one:

<Flow :steps="['Built-in defaults', 'mailcove.toml', 'MAILCOVE_* variables', 'CLI flags']" />

- **File**: `mailcove.toml` in the working directory, or `--config <path>` / `MAILCOVE_CONFIG`.
  A commented example: [`mailcove.example.toml`](https://github.com/ndnci/mailcove/blob/main/mailcove.example.toml).
- **Environment**: `MAILCOVE_<KEY>` for top-level keys, `MAILCOVE_<SECTION>__<KEY>` (double
  underscore) for nested ones, e.g. `MAILCOVE_SMTP__LISTEN`. Lists use `[a,b]`.
- **Flags**: `--mode`, `--database`, `--http`, `--smtp`, `--imap`, `--demo`, `--config`.

Print the effective configuration (secrets redacted) with `mailcove config`.

## Top level

| Key | Default | Description |
| --- | --- | --- |
| `mode` | `local` | `local`: no sign-in, optional SMTP auth, simple UI. `staging`: sign-in and SMTP auth required. |
| `database` | `mailcove.db` | SQLite file, or `:memory:` |
| `demo` | `false` | seed demo projects and messages |

## `[http]`

| Key | Default | Description |
| --- | --- | --- |
| `listen` | `0.0.0.0:8025` | UI and API address |
| `public_url` | `http://<listen>` | external URL used in links, share URLs, OIDC redirects, webhooks |
| `trust_proxy` | `false` | read the client IP from `X-Forwarded-For` |
| `allowed_origins` | `[]` | reserved for embedding the API in other origins |

## `[smtp]`

| Key | Default | Description |
| --- | --- | --- |
| `listen` | `0.0.0.0:1025` | SMTP address |
| `tls_listen` | — | implicit TLS (SMTPS) address, requires `tls` |
| `hostname` | `mailcove` | name in the greeting and `Received` headers |
| `max_message_size` | `26214400` | bytes |
| `max_recipients` | `500` | per message |
| `max_connections` | `512` | concurrent sessions |
| `require_auth` | by mode | force or relax SMTP authentication |
| `tls` | `false` | offer STARTTLS |
| `tls_cert`, `tls_key` | — | PEM files; self-signed when absent |
| `allow_insecure_auth` | `true` | accept `AUTH` (and IMAP sign-in) before STARTTLS |

## `[imap]`

[IMAP access](../guide/imap) to the inboxes, for applications that read mail. Off unless `listen`
is set. TLS (`tls`, `tls_cert`, `tls_key`) and `allow_insecure_auth` come from `[smtp]`.

| Key | Default | Description |
| --- | --- | --- |
| `listen` | — | IMAP address, e.g. `0.0.0.0:1143`; IMAP is disabled when unset |
| `tls_listen` | — | implicit TLS (IMAPS) address, requires `smtp.tls` |
| `max_connections` | `256` | concurrent sessions |

## `[auth]`

| Key | Default | Description |
| --- | --- | --- |
| `enabled` | by mode | require sign-in |
| `session_ttl_hours` | `168` | sliding session lifetime |
| `secure_cookies` | auto | `Secure` cookies; defaults to `true` when `public_url` is HTTPS |
| `initial_admin_email`, `initial_admin_password` | — | create this admin on first start |
| `password_login` | `true` | allow email/password sign-in |
| `login_rate_limit` | `10` | failed sign-ins per IP and minute |

## `[oidc]`

| Key | Default | Description |
| --- | --- | --- |
| `enabled` | `false` | enable OpenID Connect |
| `issuer_url`, `client_id`, `client_secret` | — | provider settings (discovery is automatic) |
| `display_name` | `SSO` | button label |
| `scopes` | `["email","profile"]` | extra scopes (`openid` is always requested) |
| `auto_create_users` | `false` | create unknown users on first sign-in |
| `allowed_domains` | `[]` | restrict email domains |
| `admin_emails` | `[]` | promoted to instance admin |
| `groups_claim`, `admin_group` | — | group-based admin promotion |

## `[retention]`

| Key | Default | Description |
| --- | --- | --- |
| `default_hours` | `0` | default retention (0 = forever) |
| `default_max_messages` | `0` | default cap per project (0 = unlimited) |
| `sweep_interval_secs` | `60` | housekeeping period |

## `[webhooks]`

| Key | Default | Description |
| --- | --- | --- |
| `timeout_secs` | `10` | per request |
| `max_attempts` | `5` | before a delivery is marked failed |
| `allow_private_networks` | `true` | allow loopback/private targets (disable on shared servers) |
| `max_inline_attachment` | `5242880` | largest attachment inlined as base64 |

## `[ui]` and `[log]`

| Key | Default | Description |
| --- | --- | --- |
| `ui.default_mode` | `simple` | `simple` or `advanced` for new users |
| `ui.docs_url` | this site | documentation link in the UI |
| `log.level` | `info` | `tracing` filter; `MAILCOVE_LOG` also works |
| `log.format` | `text` | `text` or `json` |

## Health and metrics

| Endpoint | Purpose |
| --- | --- |
| `GET /healthz` | liveness |
| `GET /readyz` | readiness (database reachable) |
| `GET /metrics` | Prometheus metrics: SMTP and IMAP connections, received/rejected/stored messages, webhook results, uptime |
