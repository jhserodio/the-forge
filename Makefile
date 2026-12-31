# Development tasks only. The user interface is the `forge` binary.
.PHONY: build check test install screenshot
build:
	cargo build --locked --release
check:
	cargo fmt --all -- --check
	cargo clippy --locked --all-targets -- -D warnings
test:
	cargo test --locked
install:
	cargo install --locked --path .
# The picture of the dashboard in the README, with made-up data.
screenshot:
	TZ=UTC COLORTERM=truecolor cargo run --locked --quiet --example screenshot > docs/assets/dashboard.svg
