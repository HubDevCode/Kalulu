#!/bin/bash
# Costruisce l'APK con i soli strumenti dell'SDK. La firma con la chiave vera se ci sono KALULU_KEYSTORE (il file) e
# KALULU_KEYSTORE_PASSWORD; altrimenti con una di prova fatta qui, che non va pubblicata.
# Uso: android/apk.sh [arm64-v8a] [x86_64] [universale]   (senza niente: arm64-v8a, i telefoni veri)
# Ogni nome è un'APK; «universale» le contiene tutte e due. Kalulu gira solo su queste.
# CODICE=266 mette quel numero di versione: una prova non deve superare quello della prossima uscita.
# SENZA_RUST=1 rifà solo l'involucro; PROVA=1 lascia entrare chi cerca i guasti (run-as).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
source android/ambiente.sh
every=(arm64-v8a x86_64)
packs=("$@")
[ ${#packs[@]} -gt 0 ] || packs=(arm64-v8a)
abis=()
for abi in "${every[@]}"; do [[ " ${packs[*]} " =~ \ ($abi|universale)\  ]] && abis+=("$abi"); done
for pack in "${packs[@]}"; do
  [[ " ${every[*]} universale " == *" $pack "* ]] || { echo "non so fare «$pack»: ${every[*]} universale" >&2; exit 1; }
done
tools=$ANDROID_HOME/build-tools/36.0.0
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
code=${CODICE:-$(git rev-list --count HEAD)}
built=${CARGO_TARGET_DIR:-$root/target}
mkdir -p target/android
out=$(mktemp -d "$root/target/android/apk.XXXXXX")
trap 'rm -r "${out:?}"' EXIT
mkdir -p "$out"/{res/drawable,gen,classes,files,lib}

for abi in "${abis[@]}"; do
  android/ffmpeg.sh "$abi"
  if [ -z "${SENZA_RUST:-}" ]; then
    cargo ndk -t "$abi" -P 26 build --profile android -p kalulu-android ${JOBS:+-j "$JOBS"}
  fi
  case $abi in arm64-v8a) triple=aarch64-linux-android ;; x86_64) triple=x86_64-linux-android ;; esac
  mkdir -p "$out/lib/$abi"
  "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip -o "$out/lib/$abi/libkalulu.so" "$built/$triple/android/libkalulu.so"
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

key=${KALULU_KEYSTORE:-}
if [ -n "$key" ]; then
  : "${KALULU_KEYSTORE_PASSWORD:?manca la password della chiave}"
else
  key=$root/android/prova.keystore
  KALULU_KEYSTORE_PASSWORD=android
fi
export KALULU_KEYSTORE_PASSWORD
[ -f "$key" ] || [ -n "${KALULU_KEYSTORE:-}" ] || keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias kalulu \
  -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Kalulu"
(cd "$out/files" && zip -q "$out/base.apk" classes.dex)
for pack in "${packs[@]}"; do
  inside=("$pack") end=$pack
  [ "$pack" != universale ] || inside=("${abis[@]}") end=universal
  cp "$out/base.apk" "$out/pack.apk"
  # Le librerie non si comprimono: Android le legge direttamente da qui.
  (cd "$out" && zip -q -0 -r pack.apk "${inside[@]/#/lib/}")
  "$tools/zipalign" -f -P 16 4 "$out/pack.apk" "$out/aligned.apk"
  name=target/android/Kalulu-$version-android-$end.apk
  "$tools/apksigner" sign --ks "$key" --ks-pass env:KALULU_KEYSTORE_PASSWORD --v4-signing-enabled false --out "$name" "$out/aligned.apk"
  # Con la chiave vera l'impronta è sempre quella: un'altra non aggiornerebbe chi ha già l'app.
  if [ -n "${KALULU_KEYSTORE:-}" ]; then
    "$tools/apksigner" verify --print-certs "$name" | grep -q "SHA-256 digest: $(cat android/firma.txt)" || { rm "$name"; echo "firma sbagliata: $name" >&2; exit 1; }
  fi
  ls -l "$name"
done
