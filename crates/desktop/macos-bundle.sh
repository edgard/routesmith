#!/bin/sh
# Stage a local test bundle so macOS can identify the native window and Dock item.
set -eu
cd "$(dirname "$0")"
case "$*" in
    "") build=debug ;;
    --release) build=release ;;
    *) echo "Usage: $0 [--release]" >&2; exit 2 ;;
esac
MACOSX_DEPLOYMENT_TARGET=$(plutil -extract LSMinimumSystemVersion raw Info.plist)
export MACOSX_DEPLOYMENT_TARGET
cargo build --locked --no-default-features --features preview --bin routesmith-native-preview "$@"
bundle="../../target/Routesmith Native Preview.app"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
cp Info.plist "$bundle/Contents/"
cp assets/icon.icns "$bundle/Contents/Resources/"
cp "../../target/$build/routesmith-native-preview" "$bundle/Contents/MacOS/"
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
printf '%s\n' "$PWD/$bundle"
