#!/bin/bash
# Costruisce l'APK, firmata con una chiave fatta qui, con i soli strumenti dell'SDK.
# Uso: android/apk.sh [arm64-v8a] [x86_64]   (senza niente: arm64-v8a, i telefoni veri)
# SENZA_RUST=1 rifà solo l'involucro; PROVA=1 lascia entrare chi cerca i guasti (run-as).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
source android/ambiente.sh
abis=("$@")
[ ${#abis[@]} -gt 0 ] || abis=(arm64-v8a)
tools=$ANDROID_HOME/build-tools/36.0.0
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
code=$(git rev-list --count HEAD)
built=${CARGO_TARGET_DIR:-$root/target}
mkdir -p target/android
out=$(mktemp -d "$root/target/android/apk.XXXXXX")
trap 'rm -r "${out:?}"' EXIT
mkdir -p "$out"/{res/drawable,gen,classes,files/lib}

for abi in "${abis[@]}"; do
  android/ffmpeg.sh "$abi"
  if [ -z "${SENZA_RUST:-}" ]; then
    cargo ndk -t "$abi" -P 26 build --profile android -p kalulu-android ${JOBS:+-j "$JOBS"}
  fi
  case $abi in arm64-v8a) triple=aarch64-linux-android ;; x86_64) triple=x86_64-linux-android ;; esac
  mkdir -p "$out/files/lib/$abi"
  "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip -o "$out/files/lib/$abi/libkalulu.so" "$built/$triple/android/libkalulu.so"
done

# Le icone sono le stesse dell'app: da SVG a disegni di Android.
icon() {
  local shape
  shape=$(grep -o ' d="[^"]*"' "crates/kalulu-app/assets/icons/$1.svg" | sed 's/ d="\(.*\)"/<path android:fillColor="#ffffffff" android:pathData="\1" \/>/')
  echo "<vector xmlns:android=\"http://schemas.android.com/apk/res/android\" android:width=\"24dp\" android:height=\"24dp\" android:viewportWidth=\"24\" android:viewportHeight=\"24\">$shape</vector>" > "$out/res/drawable/$2.xml"
}
for one in play pause next previous heart note close back open; do icon $one $one; done
icon heart-line heart_line
icon repeat reload

"$tools/aapt2" compile --dir android/res -o "$out/res.zip"
"$tools/aapt2" compile --dir "$out/res" -o "$out/icons.zip"
"$tools/aapt2" link -o "$out/base.apk" -I "$ANDROID_JAR" --manifest android/AndroidManifest.xml --java "$out/gen" \
  --min-sdk-version 26 --target-sdk-version 35 --version-code "$code" --version-name "$version" ${PROVA:+--debug-mode} \
  "$out/res.zip" "$out/icons.zip"
javac -nowarn -Xlint:-options -source 11 -target 11 -classpath "$ANDROID_JAR" -d "$out/classes" \
  $(find android/java "$out/gen" -name '*.java')
"$tools/d8" --release --min-api 26 --lib "$ANDROID_JAR" --output "$out/files" $(find "$out/classes" -name '*.class')
# Le librerie non si comprimono: Android le legge direttamente da qui.
(cd "$out/files" && zip -q "$out/base.apk" classes.dex && zip -q -0 -r "$out/base.apk" lib)
"$tools/zipalign" -f -P 16 4 "$out/base.apk" "$out/aligned.apk"

key=$root/android/prova.keystore
[ -f "$key" ] || keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias kalulu \
  -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Kalulu"
name=target/android/kalulu-$version-$(IFS=-; echo "${abis[*]}").apk
"$tools/apksigner" sign --ks "$key" --ks-pass pass:android --v4-signing-enabled false --out "$name" "$out/aligned.apk"
ls -l "$name"
