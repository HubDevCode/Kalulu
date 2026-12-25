#!/bin/bash
# Mette Kalulu per Linux in un file solo: target/linux/Kalulu-<versione>-linux-x86_64.AppImage
# Uso: linux/appimage.sh [programma]   (senza niente: quello di cargo build --release --locked -p kalulu-app)
# Gira dove c'è almeno glibc 2.38: Ubuntu 24.04, Debian 13, Fedora 39 e quelli dopo.
# PipeWire, fontconfig e WebKitGTK restano quelli del computer.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
program=$(realpath "${1:-${CARGO_TARGET_DIR:-$root/target}/release/kalulu}")
cd "$root"
source strumenti/scarica.sh
linux/ffmpeg.sh
work=$root/target/linux
from=$work/scaricati
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
github=https://github.com
scarica $github/NixOS/patchelf/releases/download/0.19.3/patchelf-0.19.3-x86_64.tar.gz 38861b171079e440b25ac86483284f690d0ee7921dba98b0c8fe04a9b0a11667 "$from/patchelf.tar.gz"
scarica $github/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 "$from/appimagetool"
scarica $github/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d "$from/runtime"

tmp=$(mktemp -d "$work/appimage.XXXXXX")
trap 'rm -rf "${tmp:?}"' EXIT
app=$tmp/AppDir
mkdir -p "$app"/usr/{bin,lib,share/{applications,licenses/kalulu,icons/hicolor/256x256/apps}} "$tmp/patchelf"
tar -xzf "$from/patchelf.tar.gz" -C "$tmp/patchelf"
strip -o "$app/usr/bin/kalulu" "$program"
for lib in "$work"/ffmpeg/lib/*.so.*; do
  # Con il nome che il programma cerca.
  name=$(basename "$lib")
  [[ $name =~ \.so\.[0-9]+$ ]] && strip -o "$app/usr/lib/$name" "$lib"
done
"$tmp/patchelf/bin/patchelf" --set-rpath '$ORIGIN/../lib' "$app/usr/bin/kalulu"
for lib in "$app"/usr/lib/*; do "$tmp/patchelf/bin/patchelf" --set-rpath '$ORIGIN' "$lib"; done
python3 -I linux/versioni.py 2.38 "$app/usr/bin/kalulu" "$app"/usr/lib/*

# Ogni libreria richiesta deve essere qui dentro o su ogni computer.
system=" ld-linux-x86-64.so.2 libc.so.6 libm.so.6 libstdc++.so.6 libgcc_s.so.1 libz.so.1 libfontconfig.so.1 libpipewire-0.3.so.0 "
for file in "$app"/usr/{bin,lib}/*; do
  for name in $(readelf -d "$file" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p'); do
    [[ $system == *" $name "* || -f $app/usr/lib/$name ]] && continue
    echo "$(basename "$file") vuole $name, che nel pacchetto non c'è" >&2
    exit 1
  done
done

cp linux/AppRun "$app/"
cp crates/kalulu-app/assets/kalulu.desktop "$app/"
cp crates/kalulu-app/assets/kalulu.desktop "$app/usr/share/applications/"
cp linux/kalulu.png "$app/"
cp linux/kalulu.png "$app/usr/share/icons/hicolor/256x256/apps/"
ln -s kalulu.png "$app/.DirIcon"
cp LICENSE "$app/usr/share/licenses/kalulu/Kalulu-GPLv3.txt"
cp "$work"/ffmpeg/licenze/* "$app/usr/share/licenses/kalulu/"
cargo metadata --format-version 1 --locked --filter-platform x86_64-unknown-linux-gnu | python3 -Ic 'import json,sys
for p in sorted(json.load(sys.stdin)["packages"], key=lambda p: p["name"]):
    if p["source"]: print(p["name"], p["version"], "-", p["license"] or "vedi il sorgente", "-", p["repository"] or "")' > "$app/usr/share/licenses/kalulu/librerie-Rust.txt"

name=Kalulu-$version-linux-x86_64.AppImage
chmod +x "$from/appimagetool"
# Estratto e senza schermo, così non serve FUSE per costruirla.
(cd "$tmp" && ARCH=x86_64 "$from/appimagetool" --appimage-extract-and-run --no-appstream --runtime-file "$from/runtime" AppDir "$name")
mv "$tmp/$name" "$work/"
(cd "$work" && sha256sum "$name" | tee SHA256SUMS && ls -l "$name")
