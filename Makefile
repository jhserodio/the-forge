# Development tasks only. The user interface is the `forge` binary.
.PHONY: build check test install
build:
	cargo build --locked --release
check:
	cargo fmt --all -- --check
	cargo clippy --locked --workspace --all-targets -- -D warnings
test:
	cargo test --locked --workspace
install:
	cargo install --locked --path .
