# Mailcove developer shortcuts. Rust targets run inside the official Rust image when no local
# toolchain is installed, so contributors only need Docker and Node.
RUST_IMAGE ?= mailcove-rust-dev
UID_GID := $(shell id -u):$(shell id -g)
CARGO := $(shell command -v cargo 2>/dev/null)
DOCKER_CARGO = docker run --rm --user $(UID_GID) -v "$(CURDIR):/w" -w /w \
	-e CARGO_HOME=/w/.cache/cargo -e CARGO_TARGET_DIR=/w/target $(RUST_IMAGE) cargo
RUN_CARGO = $(if $(CARGO),cargo,$(DOCKER_CARGO))
RUST_DEPS = $(if $(CARGO),,rust-image)

.DEFAULT_GOAL := help

help: ## List the available targets
	@grep -E '^[a-z-]+:.*## ' $(MAKEFILE_LIST) | sed 's/:.*## /\t/'

rust-image:
	@docker image inspect $(RUST_IMAGE) >/dev/null 2>&1 || docker build -q -t $(RUST_IMAGE) -f infrastructure/dev/rust.Dockerfile infrastructure/dev

.PHONY: help rust-image dev web-dev web-build rust-check rust-test rust-lint fmt build docker docs-dev

web-dev: ## Run the Vite dev server (proxies /api to localhost:8025)
	pnpm --filter mailcove-web dev

web-build: ## Build the web UI into web/dist (embedded by the server)
	pnpm --filter mailcove-web build

rust-check: $(RUST_DEPS)
	$(RUN_CARGO) check --all-targets

rust-test: $(RUST_DEPS)
	$(RUN_CARGO) test

rust-lint: $(RUST_DEPS)
	$(RUN_CARGO) clippy --all-targets -- -D warnings

fmt: $(RUST_DEPS)
	$(RUN_CARGO) fmt --all

build: web-build $(RUST_DEPS) ## Build the release binary with the embedded UI
	$(RUN_CARGO) build --release

dev: $(RUST_DEPS) ## Run the server with a local SQLite database
	$(RUN_CARGO) run -- serve --mode local --database ./data/mailcove.db

docker: ## Build the full Docker image locally
	docker build -t ghcr.io/ndnci/mailcove:dev .

docs-dev:
	pnpm --filter mailcove-docs dev
