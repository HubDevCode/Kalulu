#!/bin/bash
# Da Linux fa Kalulu per Windows: la cartella da portare in giro, il suo zip e l'installatore.
# Servono mingw-w64, meson, zip, 7z e wine (solo per NSIS, in una cartella a parte e senza finestre).
# SENZA_RUST=1 rifà solo l'involucro.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
source windows/ambiente.sh
windows/ffmpeg.sh
work=$root/target/windows
from=$work/scaricati
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
scarica https://github.com/microsoft/onnxruntime/releases/download/v1.31.1/onnxruntime-win-x64-1.31.1.zip \
  5869e26bb25314375f2d5ef1877e3ea06b1543d6c710e6e4a1ec2f7177ab4b2c "$from/onnxruntime.zip"
scarica "https://downloads.sourceforge.net/project/nsis/NSIS%203/3.11/nsis-3.11.zip" \
  c7d27f780ddb6cffb4730138cd1591e841f4b7edb155856901cdf5f214394fa1 "$from/nsis.zip"
[ -n "${SENZA_RUST:-}" ] || cargo build --release --locked --target $WINDOWS_TARGET -p kalulu-app ${JOBS:+-j "$JOBS"}

tmp=$(mktemp -d)
trap 'WINEPREFIX=$tmp/wine wineserver -k 2>/dev/null || true; rm -rf "${tmp:?}"' EXIT
out=$tmp/Kalulu
mkdir -p "$out/licenze"
cp "${CARGO_TARGET_DIR:-$root/target}/$WINDOWS_TARGET/release/kalulu.exe" "$out/"
cp windows/LEGGIMI.txt "$out/"

# Il caricatore di WebView2 è quello della libreria che usiamo.
loader=$(cargo metadata --format-version 1 --locked --filter-platform $WINDOWS_TARGET |
  python3 -Ic 'import json,sys,os; print(next(os.path.dirname(p["manifest_path"]) for p in json.load(sys.stdin)["packages"] if p["name"]=="webview2-com-sys"))')
cp "$loader/x64/WebView2Loader.dll" "$out/"
echo "86545b66cdb0603bc26b626fb9ad610cb6e71f28d468f5ea66df23b03dda96d5  $out/WebView2Loader.dll" | sha256sum -c --quiet -
mkdir "$tmp/ort"
7z x -bso0 -o"$tmp/ort" "$from/onnxruntime.zip" '*/lib/onnxruntime.dll' '*/LICENSE' '*/ThirdPartyNotices.txt'
cp "$tmp"/ort/*/lib/onnxruntime.dll "$out/"
cp "$tmp"/ort/*/LICENSE "$out/licenze/ONNX-Runtime-MIT.txt"
cp "$tmp"/ort/*/ThirdPartyNotices.txt "$out/licenze/ONNX-Runtime-altri.txt"
cp LICENSE "$out/licenze/Kalulu-GPLv3.txt"
cp windows/licenze/* "$work"/ffmpeg/licenze/* "$out/licenze/"
cargo metadata --format-version 1 --locked --filter-platform $WINDOWS_TARGET | python3 -Ic 'import json,sys
for p in sorted(json.load(sys.stdin)["packages"], key=lambda p: p["name"]):
    if p["source"]: print(p["name"], p["version"], "-", p["license"] or "vedi il sorgente", "-", p["repository"] or "")' > "$out/licenze/librerie-Rust.txt"

# Ogni DLL richiesta deve essere accanto o dentro Windows.
system=" advapi32 avrt bcrypt bcryptprimitives combase comctl32 comdlg32 crypt32 dbghelp d3d11 dwmapi dwrite dxgi gdi32 imm32 iphlpapi kernel32 mfplat msvcrt ncrypt normaliz ntdll ole32 oleaut32 opengl32 powrprof propsys psapi rpcrt4 secur32 setupapi shcore shell32 shlwapi uiautomationcore user32 userenv uxtheme version winmm winspool.drv ws2_32 "
# Le porta Visual C++ Redistributable: solo per ONNX Runtime.
visual=" msvcp140 msvcp140_1 vcruntime140 vcruntime140_1 "
for file in "$out"/*.{exe,dll}; do
  for name in $(x86_64-w64-mingw32-objdump -p "$file" | sed -n 's/^\s*DLL Name: //p' | tr 'A-Z' 'a-z'); do
    short=${name%.dll}
    case $short in api-ms-win-*) continue ;; esac
    [[ $system == *" $short "* ]] && continue
    [[ $(basename "$file") == onnxruntime.dll && $visual == *" $short "* ]] && continue
    [ -f "$out/$name" ] && continue
    echo "$(basename "$file") vuole $name, che nel pacchetto non c'è" >&2
    exit 1
  done
done

name=Kalulu-$version-windows-x64
rm -rf "$work/Kalulu" "$work/$name"{.zip,-setup.exe}
cp -r "$out" "$work/Kalulu"
(cd "$tmp" && zip -q -9 -r "$work/$name.zip" Kalulu)

# L'installatore, e l'elenco dei file che dovrà togliere.
cp crates/kalulu-app/windows/kalulu.ico windows/kalulu.nsi "$tmp/"
(cd "$out" && { find . -type f -printf 'Delete "$INSTDIR\\%P"\n' | tr / '\\'; echo 'RMDir "$INSTDIR\licenze"'; }) > "$tmp/togli.nsh"
mkdir "$tmp/nsis"
7z x -bso0 -o"$tmp/nsis" "$from/nsis.zip"
export WINEPREFIX=$tmp/wine WINEDEBUG=-all WINEDLLOVERRIDES="winemenubuilder.exe=d;mscoree=d;mshtml=d" DISPLAY= WAYLAND_DISPLAY=
wineboot -i >/dev/null 2>&1
wine reg add 'HKCU\Software\Wine\Drivers' /v Graphics /d null /f >/dev/null 2>&1
(cd "$tmp" && wine nsis/nsis-3.11/makensis.exe /V2 /INPUTCHARSET UTF8 /DVERSIONE="$version" '/DDA=Kalulu' "/DFUORI=$name-setup.exe" kalulu.nsi)
cp "$tmp/$name-setup.exe" "$work/"
(cd "$work" && sha256sum "$name"{.zip,-setup.exe} | tee SHA256SUMS && ls -l "$name"{.zip,-setup.exe})
