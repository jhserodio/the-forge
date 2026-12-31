# Development tasks only. The user interface is the `forge` binary.
.PHONY: build check test install
build:
	cargo build --locked --release
check:
	cargo fmt --all -- --check
	cargo clippy --locked --all-targets -- -D warnings
test:
	cargo test --locked
install:
	cargo install --locked --path .
