#!/bin/bash
# Costruisce la FFmpeg per Windows che finisce dentro a kalulu.exe, con x264 e dav1d.
# Serve solo mingw-w64 e meson; l'assemblatore nasm si costruisce qui.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
source "$root/windows/ambiente.sh"
work=$root/target/windows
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
scarica https://ffmpeg.org/releases/ffmpeg-8.0.1.tar.xz 05ee0b03119b45c0bdb4df654b96802e909e0a752f72e4fe3794f487229e5a41 "$from/ffmpeg.tar.xz"

rm -rf "${build:?}" "${out:?}"
unpack() { mkdir -p "$build/$1"; tar -xf "$from/$2" -C "$build/$1" --strip-components=1; cd "$build/$1"; }
cross=x86_64-w64-mingw32-
export PATH=$build/strumenti/bin:$PATH
export PKG_CONFIG_LIBDIR=$out/lib/pkgconfig

unpack nasm nasm.tar.xz
./configure --prefix="$build/strumenti" >configure.log
make -j"$jobs" >make.log 2>&1
make install >/dev/null 2>&1

unpack x264 x264.tar.bz2
./configure --prefix="$out" --host=x86_64-w64-mingw32 --cross-prefix=$cross --enable-static --disable-cli --disable-opencl --bit-depth=8 >configure.log
make -j"$jobs" >make.log 2>&1
make install >/dev/null

unpack dav1d dav1d.tar.xz
cat > croce.txt <<F
[binaries]
c = '${cross}gcc'
ar = '${cross}ar'
strip = '${cross}strip'
windres = '${cross}windres'
nasm = '$build/strumenti/bin/nasm'
[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
F
meson setup fatto --cross-file croce.txt --prefix="$out" --libdir=lib --buildtype=release --default-library=static \
  -Denable_tools=false -Denable_tests=false >configure.log
ninja -C fatto -j"$jobs" install >make.log

unpack ffmpeg ffmpeg.tar.xz
./configure --prefix="$out" --target-os=mingw32 --arch=x86_64 --cross-prefix=$cross --enable-cross-compile --pkg-config=pkg-config \
  --pkg-config-flags=--static --enable-static --disable-shared --enable-gpl --enable-version3 --disable-programs --disable-doc --disable-debug --disable-autodetect \
  --disable-avdevice --disable-avfilter --enable-w32threads --enable-schannel --enable-libx264 --enable-libdav1d \
  --disable-encoders --enable-encoder=aac,libx264 >configure.log
make -j"$jobs" >make.log 2>&1
make install >/dev/null
mkdir -p "$out/licenze"
cp "$build/ffmpeg/COPYING.GPLv3" "$out/licenze/FFmpeg-GPLv3.txt"
cp "$build/ffmpeg/LICENSE.md" "$out/licenze/FFmpeg.md"
cp "$build/x264/COPYING" "$out/licenze/x264-GPLv2.txt"
cp "$build/dav1d/COPYING" "$out/licenze/dav1d-BSD.txt"
rm -rf "${build:?}"
echo "$recipe" >"$out/ricetta"
