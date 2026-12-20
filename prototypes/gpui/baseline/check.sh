#!/usr/bin/env bash
# Compare the two production graphs without building or running either app.
set -euo pipefail

baseline=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)
cd "$baseline/../../.."
commit=d9aa5a45308b404cc52653db9adb56a860ba66c4
host=$(cargo --version --verbose | awk '/^host:/ {print $2}')
output="$PWD/prototypes/gpui/target/baseline/$host"
mkdir -p "$output"
source_dir=$(mktemp -d "$output/source.XXXXXXXX")
trap 'rm -rf "$source_dir"' EXIT
git archive "$commit" Cargo.toml Cargo.lock crates src-tauri | tar -xf - -C "$source_dir"

tree_for() {
  local manifest=$1 target=$2 package=$3
  shift 3
  # Normalize checkout paths and Windows separators, retaining edges and feature sets.
  cargo tree --manifest-path "$manifest" --frozen --target "$target" -p "$package" "$@" \
    -e features,no-dev --color never --charset ascii --format '{p} [{f}]' |
    tr -d '\r' | tr '\134' '/' | sed -E 's# \(.*/(crates/[a-z]+|src-tauri)\) # (\1) #'
}

trees() {
  local manifest=$1 destination=$2 target
  mkdir -p "$destination"
  for target in aarch64-apple-darwin x86_64-apple-darwin x86_64-pc-windows-msvc x86_64-unknown-linux-gnu; do
    tree_for "$manifest" "$target" routesmith-desktop --features custom-protocol > "$destination/routesmith-desktop.$target.tree"
    tree_for "$manifest" "$target" routesmith-worker > "$destination/routesmith-worker.$target.tree"
  done
  (
    cd "$destination"
    export LC_ALL=C
    if command -v sha256sum >/dev/null; then
      sha256sum routesmith-*.tree
    else
      shasum -a 256 routesmith-*.tree
    fi
  ) > "$destination/SHA256SUMS"
}

trees "$source_dir/Cargo.toml" "$output/production"
trees "$PWD/Cargo.toml" "$output/current"
echo "Dependency trees in $output"
# Build dependencies depend on the Cargo host even with an explicit target.
if [[ $host == aarch64-apple-darwin ]]; then
  diff -u "$baseline/SHA256SUMS" "$output/production/SHA256SUMS"
fi
diff -u "$output/production/SHA256SUMS" "$output/current/SHA256SUMS"
echo "All eight production feature trees match $commit."
