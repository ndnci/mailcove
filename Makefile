# Mailcove developer shortcuts. Rust targets run inside the official Rust image when no local
# toolchain is installed, so contributors only need Docker and Node.
RUST_IMAGE ?= rust:1-bookworm
UID_GID := $(shell id -u):$(shell id -g)
CARGO := $(shell command -v cargo 2>/dev/null)
DOCKER_CARGO = docker run --rm --user $(UID_GID) -v $(CURDIR):/w -w /w \
	-e CARGO_HOME=/w/.cache/cargo -e CARGO_TARGET_DIR=/w/target $(RUST_IMAGE) cargo
RUN_CARGO = $(if $(CARGO),cargo,$(DOCKER_CARGO))

.PHONY: dev web-dev web-build rust-check rust-test rust-lint fmt build docker docs-dev

web-dev: ## Run the Vite dev server (proxies /api to localhost:8025)
	pnpm --filter mailcove-web dev

web-build: ## Build the web UI into web/dist (embedded by the server)
	pnpm --filter mailcove-web build

rust-check:
	$(RUN_CARGO) check --all-targets

rust-test:
	$(RUN_CARGO) test

rust-lint:
	$(RUN_CARGO) clippy --all-targets -- -D warnings

fmt:
	$(RUN_CARGO) fmt --all

build: web-build ## Build the release binary with the embedded UI
	$(RUN_CARGO) build --release

dev: ## Run the server with a local SQLite database
	$(RUN_CARGO) run -- serve --mode local --database ./data/mailcove.db

docker: ## Build the full Docker image locally
	docker build -t ghcr.io/ndnci/mailcove:dev .

docs-dev:
	pnpm --filter mailcove-docs dev
