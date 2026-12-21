#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
test "$(uname -sm)" = "Darwin arm64"
bench=crates/desktop/bench
export CARGO_NET_OFFLINE=true
sh "$bench/build.sh"
target/release/routesmith-native-preview --workflow
target/release/routesmith-native-preview --layouts
sh crates/desktop/macos-bundle.sh --release
python3 -B "$bench/macos_package.py"
python3 -B "$bench/candidate.py"
python3 -B "$bench/vault.py"
export ROUTESMITH_TEST_NATIVE_REOPEN=1
cargo test --frozen --release -p routesmith-application --features synthetic --test upgrade -- --nocapture
cargo test --frozen --release -p routesmith-application --features synthetic --lib recovery:: -- --nocapture --test-threads=1
python3 -B "$bench/macos_actions.py"
python3 -B "$bench/macos_actions.py" --events
