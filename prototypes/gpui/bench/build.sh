#!/bin/sh
export MACOSX_DEPLOYMENT_TARGET=14.0
set -eu
cd "$(dirname "$0")/../../.."
cargo test --release --frozen -p routesmith-application --features synthetic --test fixtures -- --include-ignored --test-threads=1
cargo build --frozen --release --manifest-path prototypes/gpui/Cargo.toml --features window-check
swiftc -module-cache-path prototypes/gpui/target/swift-module-cache -O -parse-as-library \
    prototypes/gpui/bench/capture.swift -o prototypes/gpui/target/capture
