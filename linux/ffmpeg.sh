#!/bin/bash
# Costruisce la FFmpeg che va nell'AppImage: quella di sistema ne tira dietro altre cento.
# Il programma vuole la stessa versione maggiore con cui è stato compilato: se la FFmpeg di sistema cambia, cambia anche qui.
# Servono gcc, make, perl e meson; l'assemblatore nasm si costruisce qui.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
source "$root/strumenti/scarica.sh"
work=$root/target/linux
out=$work/ffmpeg
# Se questa ricetta cambia si rifà.
recipe=$(sha256sum < "$0")
[ "$(cat "$out/ricetta" 2>/dev/null)" = "$recipe" ] && exit 0
from=$work/scaricati
build=$work/costruzione
jobs=${JOBS:-6}
X264=b35605ace3ddf7c1a5d67a2eb553f034aef41d55
scarica https://www.nasm.us/pub/nasm/releasebuilds/2.16.03/nasm-2.16.03.tar.xz 1412a1c760bbd05db026b6c0d1657affd6631cd0a63cddb6f73cc6d4aa616148 "$from/nasm.tar.xz"
scarica https://code.videolan.org/videolan/x264/-/archive/$X264/x264-$X264.tar.bz2 6eeb82934e69fd51e043bd8c5b0d152839638d1ce7aa4eea65a3fedcf83ff224 "$from/x264.tar.bz2"
scarica https://downloads.videolan.org/pub/videolan/dav1d/1.5.5/dav1d-1.5.5.tar.xz ca96b1d0ba3f01f55de7231d775892b64994ba061aaeeaaa4f662a390b3abf9e "$from/dav1d.tar.xz"
scarica https://github.com/openssl/openssl/releases/download/openssl-3.5.10/openssl-3.5.10.tar.gz 809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03 "$from/openssl.tar.gz"
scarica https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz 1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433 "$from/ffmpeg-9.1.tar.xz"

rm -rf "${build:?}" "${out:?}"
unpack() { mkdir -p "$build/$1"; tar -xf "$from/$2" -C "$build/$1" --strip-components=1; cd "$build/$1"; }
# Le aggiunte finiscono dentro alle librerie di FFmpeg: qui restano solo per costruirle.
static=$build/statiche
export PATH=$build/strumenti/bin:$PATH
export PKG_CONFIG_LIBDIR=$static/lib/pkgconfig

unpack nasm nasm.tar.xz
./configure --prefix="$build/strumenti" >configure.log
make -j"$jobs" >make.log 2>&1
make install >/dev/null 2>&1

unpack x264 x264.tar.bz2
./configure --prefix="$static" --enable-static --enable-pic --disable-cli --disable-opencl --bit-depth=8 >configure.log
make -j"$jobs" >make.log 2>&1
make install >/dev/null

unpack dav1d dav1d.tar.xz
meson setup fatto --prefix="$static" --libdir=lib --buildtype=release --default-library=static -Db_staticpic=true \
  -Denable_tools=false -Denable_tests=false >configure.log
ninja -C fatto -j"$jobs" install >make.log

# I certificati sono quelli del computer: li indica AppRun.
unpack openssl openssl.tar.gz
./Configure linux-x86_64 --prefix="$static" --libdir=lib --openssldir=/etc/ssl no-shared no-tests no-apps no-docs no-module no-legacy no-engine >configure.log
make -j"$jobs" >make.log 2>&1
make install_sw >/dev/null

unpack ffmpeg ffmpeg-9.1.tar.xz
./configure --prefix="$out" --pkg-config-flags=--static --enable-shared --disable-static --enable-gpl --enable-version3 \
  --disable-programs --disable-doc --disable-debug --disable-autodetect --disable-avdevice --disable-avfilter \
  --enable-zlib --enable-openssl --enable-libx264 --enable-libdav1d --disable-encoders --enable-encoder=aac,libx264 >configure.log
make -j"$jobs" >make.log 2>&1
make install >/dev/null
mkdir -p "$out/licenze"
cp "$build/ffmpeg/COPYING.GPLv3" "$out/licenze/FFmpeg-GPLv3.txt"
cp "$build/ffmpeg/LICENSE.md" "$out/licenze/FFmpeg.md"
cp "$build/x264/COPYING" "$out/licenze/x264-GPLv2.txt"
cp "$build/dav1d/COPYING" "$out/licenze/dav1d-BSD.txt"
cp "$build/openssl/LICENSE.txt" "$out/licenze/OpenSSL-Apache2.txt"
rm -rf "${build:?}" "$out/include" "$out/share"
echo "$recipe" >"$out/ricetta"
