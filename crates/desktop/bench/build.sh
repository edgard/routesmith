#!/bin/sh
export MACOSX_DEPLOYMENT_TARGET=14.0
set -eu
cd "$(dirname "$0")/../../.."
cargo test --release --frozen -p routesmith-application --features synthetic --test fixtures -- --ignored --exact large_libraries touring --test-threads=1
cargo build --frozen --release --no-default-features --features window-check --bin routesmith-native-preview
swiftc -module-cache-path target/swift-module-cache -O -parse-as-library \
    crates/desktop/bench/capture.swift -o target/capture
