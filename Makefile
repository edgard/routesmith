.PHONY: preview setup check test smoke

preview:
	npm run demo

setup:
	npm ci
	cargo fetch --locked

check:
	npm run check
	cargo fmt --all -- --check
	cargo clippy --locked --workspace --all-targets -- -D warnings
	cargo clippy --locked --workspace --all-targets --features synthetic -- -D warnings

test:
	node --test scripts/ci/*.test.mjs
	npm test
	npm run build
	npm run test:ui
	cargo test --locked --workspace --features synthetic
	cargo test --locked --workspace

smoke:
	npm run test:native
