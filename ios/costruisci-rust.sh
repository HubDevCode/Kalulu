#!/bin/bash
# La libreria in Rust per l'iPhone o per il simulatore. La chiama Xcode prima di compilare Swift.
set -euo pipefail

PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
cd "$(dirname "$0")/.."

case "${PLATFORM_NAME:-iphoneos}" in
    iphonesimulator) target=aarch64-apple-ios-sim ;;
    *) target=aarch64-apple-ios ;;
esac
rustup target list --installed | grep -qx "$target" || rustup target add "$target"

# Le variabili di Xcode sono per l'iPhone, ma cargo compila anche pezzi che girano sul Mac.
env -u SDKROOT -u LIBRARY_PATH IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-26.1}" \
    cargo build --release --locked -p kalulu-ios --target "$target"

to="${RUST_LIBRARY_DIR:-target/ios}"
mkdir -p "$to"
cp "target/$target/release/libkalulu_ios.a" "$to/"
