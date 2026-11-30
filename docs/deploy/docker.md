# Docker

## Images

| Image | Size | Contents |
| --- | --- | --- |
| `ghcr.io/ndnci/mailcove` | ~11 MB | SMTP + API + web UI |
| `ghcr.io/ndnci/mailcove-headless` | ~11 MB | SMTP + API (no UI) |

Both are multi-architecture (`linux/amd64`, `linux/arm64`), built `FROM scratch` with a single
static binary, run as UID/GID `65532`, store data in the `/data` volume and declare a
`HEALTHCHECK` (`/mailcove healthcheck`). A running instance uses a few MB of RAM.

| Tag | Meaning |
| --- | --- |
| `latest` | latest release |
| `1`, `1.2`, `1.2.3` | semantic versions |
| `edge` | `main` branch |
| `sha-<commit>` | a specific commit |

Pin a version in production (`ghcr.io/ndnci/mailcove:1`).

## Ports and volume

| Port | Purpose |
| --- | --- |
| `1025` | SMTP (STARTTLS when `smtp.tls = true`) |
| `8025` | web UI, REST API, SSE, `/healthz`, `/readyz`, `/metrics` |
| `1465` | implicit TLS if you set `MAILCOVE_SMTP__TLS_LISTEN=0.0.0.0:1465` |

`/data/mailcove.db` holds everything (WAL mode adds `-wal` and `-shm` files). For throwaway CI
containers use `--database :memory:`.

## Examples

```sh
# Local, persistent
docker run -d -p 1025:1025 -p 8025:8025 -v mailcove-data:/data ghcr.io/ndnci/mailcove

# CI, in memory, without UI
docker run -d -p 1025:1025 -p 8025:8025 ghcr.io/ndnci/mailcove-headless --database :memory:

# Staging mode with an initial admin
docker run -d -p 587:1025 -p 127.0.0.1:8025:8025 -v mailcove-data:/data \
  -e MAILCOVE_MODE=staging \
  -e MAILCOVE_HTTP__PUBLIC_URL=https://mail.staging.example.com \
  -e MAILCOVE_HTTP__TRUST_PROXY=true \
  -e MAILCOVE_AUTH__INITIAL_ADMIN_EMAIL=admin@example.com \
  -e MAILCOVE_AUTH__INITIAL_ADMIN_PASSWORD='a long password' \
  ghcr.io/ndnci/mailcove
```

Every [configuration](../reference/configuration) key is available as an environment variable.

## Building locally

```sh
docker build --target full -t mailcove .
docker build --target headless -t mailcove-headless .
```

The Dockerfile builds the UI with Node, cross-compiles the Rust binary for the target platform
with [`tonistiigi/xx`](https://github.com/tonistiigi/xx) (no QEMU emulation, so arm64 images build
fast) and copies it into an empty image.
