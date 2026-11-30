# Toolchain image used by `make rust-*` when cargo is not installed locally.
FROM rust:1-bookworm
RUN rustup component add clippy rustfmt
