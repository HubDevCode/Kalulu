#!/bin/bash
# La libreria in Rust per l'iPhone o per il simulatore. La chiama Xcode prima di compilare Swift.
set -euo pipefail

PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
cd "$(dirname "$0")/.."

case "${PLATFORM_NAME:-iphoneos}" in
    iphonesimulator) target=aarch64-apple-ios-sim kind=simulatore sdk=iphonesimulator end=-simulator ;;
    *) target=aarch64-apple-ios kind=iphone sdk=iphoneos end= ;;
esac
ios="${IPHONEOS_DEPLOYMENT_TARGET:-26.1}"
rustup target list --installed | grep -qx "$target" || rustup target add "$target"
ios/ffmpeg.sh "$kind"

# bindgen non sa dove sono gli header di Apple, e clang non conosce il nome che Rust dà al simulatore.
export "BINDGEN_EXTRA_CLANG_ARGS_${target//-/_}=--target=arm64-apple-ios$ios$end -isysroot $(xcrun --sdk $sdk --show-sdk-path)"

# Come la release ma senza la LTO, che chiede troppa memoria: ciò che non serve lo toglie il linker di Xcode. I nomi
# restano, per leggere i crash.
profile=(--profile iphone --config 'profile.iphone.inherits="release"' --config 'profile.iphone.lto=false' --config 'profile.iphone.strip=false')

# Le variabili di Xcode sono per l'iPhone, ma cargo compila anche pezzi che girano sul Mac.
env -u SDKROOT -u LIBRARY_PATH IPHONEOS_DEPLOYMENT_TARGET="$ios" \
    cargo build "${profile[@]}" --locked -p kalulu-ios --target "$target"

to="${RUST_LIBRARY_DIR:-target/ios}"
mkdir -p "$to"
cp "${CARGO_TARGET_DIR:-target}/$target/iphone/libkalulu_ios.a" "$to/"
