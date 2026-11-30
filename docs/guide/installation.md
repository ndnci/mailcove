# Installation

## Docker (recommended)

```sh
docker run -d --name mailcove -p 1025:1025 -p 8025:8025 -v mailcove-data:/data ghcr.io/ndnci/mailcove
```

Open <http://localhost:8025> and send mail to `localhost:1025`.

Two images are published to the GitHub Container Registry for `linux/amd64` and `linux/arm64`:

| Image | Contents | Use it for |
| --- | --- | --- |
| `ghcr.io/ndnci/mailcove` | SMTP + API + web UI | everything (default) |
| `ghcr.io/ndnci/mailcove-headless` | SMTP + API, no UI | CI service containers |

Tags: `latest` (last release), `1`, `1.2`, `1.2.3`, `edge` (main branch) and `sha-<commit>`.
Both images are built `FROM scratch`, run as an unprivileged user (UID 65532) and include a
`HEALTHCHECK`.

::: tip Why a single image instead of one per service?
Mailcove is one process (SMTP, HTTP, realtime, webhooks and housekeeping share the same binary
and the same SQLite file), so there is nothing to split. The headless variant only drops the
embedded UI for the smallest possible CI image.
:::

## Docker Compose

```yaml
services:
  mailcove:
    image: ghcr.io/ndnci/mailcove:latest
    ports: ["1025:1025", "8025:8025"]
    volumes: [mailcove-data:/data]
volumes:
  mailcove-data:
```

The repository ships a [local compose file](https://github.com/ndnci/mailcove/blob/main/docker-compose.yml),
a [staging compose file](../deploy/staging) and a [Coolify template](../deploy/coolify).

## Binaries

Download the archive for your platform from the
[releases page](https://github.com/ndnci/mailcove/releases) (Linux static musl, macOS, Windows),
then:

```sh
./mailcove            # same as `mailcove serve`
./mailcove --help
```

See [Binaries](../deploy/binaries) for a systemd unit.

## From source

```sh
git clone https://github.com/ndnci/mailcove && cd mailcove
corepack enable && pnpm install && pnpm build   # builds the UI into web/dist
cargo build --release                           # embeds web/dist into the binary
./target/release/mailcove
```

No local Rust toolchain? `make build` runs Cargo inside a container.
