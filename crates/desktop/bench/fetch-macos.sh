#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo fetch --locked
# GPUI's shader build runs cargo metadata from the Apple crate's own workspace.
manifest=$(cargo metadata --frozen --format-version 1 |
    jq -er '.packages[] | select(.name == "gpui_platform_apple") | .manifest_path')
cargo metadata --locked --manifest-path "$manifest" --format-version 1 >/dev/null
