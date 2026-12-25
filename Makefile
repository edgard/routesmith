BENCH := crates/desktop/bench
PREVIEW := --no-default-features --features preview --bin routesmith-native-preview
DRIVER := --no-default-features --features window-check --bin routesmith-native-preview

.PHONY: build run setup check test preview smoke package candidate verify-mac benchmark
build:
	cargo build --locked --release --workspace

run: build
	cargo run --locked --release --bin routesmith-native

setup:
ifeq ($(shell uname -s),Darwin)
	sh $(BENCH)/fetch-macos.sh
else
	cargo fetch --locked
endif

check:
	cargo fmt --all -- --check
	cargo check --locked --workspace
	cargo check --locked $(DRIVER)
	python3 -B -m unittest discover -s $(BENCH) -p 'test_*.py'

test:
	cargo test --locked --release -p routesmith-native --lib
	cargo test --locked --release -p routesmith-worker
	cargo test --locked --release -p routesmith-application --lib
	cargo test --locked --release -p routesmith-domain -p routesmith-adapters -p routesmith-application --features synthetic --lib
	cargo test --locked --release -p routesmith-application --features synthetic --test desktop --test workflows --test mutations --test upgrade --test fixtures
	python3 -B -m unittest discover -s $(BENCH) -p 'test_*.py'

preview:
	cargo run --locked --release $(PREVIEW)

smoke:
	cargo run --locked --release $(DRIVER)

package:
	python3 -B crates/desktop/package.py

candidate:
	test "$$(uname -sm)" = "Darwin arm64"
	python3 -B $(BENCH)/qualification.py crates/desktop/measurements/migration --release
	$(MAKE) package

verify-mac: build test
	sh $(BENCH)/verify-mac.sh

benchmark:
	sh $(BENCH)/benchmark.sh
