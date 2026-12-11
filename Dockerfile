# syntax=docker/dockerfile:1.7
#
# Mailcove images (one static binary on `scratch`):
#   docker build --target full     -t ghcr.io/ndnci/mailcove .           # SMTP + API + web UI
#   docker build --target headless -t ghcr.io/ndnci/mailcove-headless .  # SMTP + API (CI services)
#
# The Rust binary is cross-compiled for the target platform on the build platform (no QEMU),
# statically linked against musl.

ARG RUST_VERSION=1
ARG NODE_VERSION=24

# ---------------------------------------------------------------- web UI
FROM --platform=$BUILDPLATFORM node:${NODE_VERSION}-alpine AS web
WORKDIR /src
RUN corepack enable
COPY package.json pnpm-workspace.yaml pnpm-lock.yaml ./
COPY web/package.json web/
RUN --mount=type=cache,id=pnpm,target=/root/.local/share/pnpm/store pnpm install --frozen-lockfile --filter mailcove-web
COPY web web
RUN pnpm --filter mailcove-web build

# ---------------------------------------------------------------- Rust toolchain
FROM --platform=$BUILDPLATFORM tonistiigi/xx:1.10.0 AS xx
FROM --platform=$BUILDPLATFORM rust:${RUST_VERSION}-alpine AS rust
COPY --from=xx / /
RUN apk add --no-cache clang lld musl-dev file
ARG TARGETPLATFORM
RUN xx-apk add --no-cache musl-dev gcc
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY server server
COPY --from=web /src/web/dist web/dist
# Empty data directory owned by the runtime user (scratch has no mkdir).
RUN mkdir -p /out/data && chown 65532:65532 /out/data

FROM rust AS build-full
ARG TARGETPLATFORM
# One registry cache per build: parallel builds unpacking the same crates would collide.
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=cargo-registry-full-${TARGETPLATFORM} \
    --mount=type=cache,target=/src/target,id=target-full-${TARGETPLATFORM} \
    xx-cargo build --release --locked \
    && xx-verify --static target/$(xx-cargo --print-target-triple)/release/mailcove \
    && cp target/$(xx-cargo --print-target-triple)/release/mailcove /out/mailcove

FROM rust AS build-headless
ARG TARGETPLATFORM
# One registry cache per build: parallel builds unpacking the same crates would collide.
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=cargo-registry-headless-${TARGETPLATFORM} \
    --mount=type=cache,target=/src/target,id=target-headless-${TARGETPLATFORM} \
    xx-cargo build --release --locked --no-default-features \
    && xx-verify --static target/$(xx-cargo --print-target-triple)/release/mailcove \
    && cp target/$(xx-cargo --print-target-triple)/release/mailcove /out/mailcove

# ---------------------------------------------------------------- runtime images
FROM scratch AS runtime-base
ENV MAILCOVE_DATABASE=/data/mailcove.db \
    MAILCOVE_HTTP__LISTEN=0.0.0.0:8025 \
    MAILCOVE_SMTP__LISTEN=0.0.0.0:1025
USER 65532:65532
EXPOSE 1025 1143 8025
VOLUME ["/data"]
HEALTHCHECK --interval=15s --timeout=3s --start-period=5s --retries=3 CMD ["/mailcove", "healthcheck"]
ENTRYPOINT ["/mailcove"]
CMD ["serve"]

FROM runtime-base AS headless
LABEL org.opencontainers.image.title="mailcove-headless" \
      org.opencontainers.image.description="Mailcove SMTP capture server and API without the web UI (CI services)" \
      org.opencontainers.image.source="https://github.com/ndnci/mailcove" \
      org.opencontainers.image.licenses="MIT"
COPY --from=build-headless --chown=65532:65532 /out/data /data
COPY --from=build-headless /out/mailcove /mailcove

FROM runtime-base AS full
LABEL org.opencontainers.image.title="mailcove" \
      org.opencontainers.image.description="Mailcove: SMTP capture server with a modern web UI for local development, staging and CI" \
      org.opencontainers.image.source="https://github.com/ndnci/mailcove" \
      org.opencontainers.image.licenses="MIT"
COPY --from=build-full --chown=65532:65532 /out/data /data
COPY --from=build-full /out/mailcove /mailcove

# ---------------------------------------------------------------- release binaries
# docker buildx build --target binaries --platform linux/amd64,linux/arm64 --output type=local,dest=out .
FROM scratch AS binaries
COPY --from=build-full /out/mailcove /mailcove-full
COPY --from=build-headless /out/mailcove /mailcove-headless

# Default target: the full image.
FROM full
