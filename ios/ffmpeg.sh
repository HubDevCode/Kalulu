#!/bin/bash
# Costruisce la FFmpeg ridotta per iPhone: la stessa di android/ffmpeg.sh, con VideoToolbox al posto di MediaCodec.
# Uso, su un Mac con Xcode: ios/ffmpeg.sh iphone|simulatore
set -euo pipefail
VERSION=8.0.1
SUM=05ee0b03119b45c0bdb4df654b96802e909e0a752f72e4fe3794f487229e5a41
# Come IPHONEOS_DEPLOYMENT_TARGET nel progetto.
IOS=26.1
kind=${1:-}
root=$(cd "$(dirname "$0")/.." && pwd)
work=$root/target/ios
out=$work/ffmpeg/$kind
case $kind in
  iphone) sdk=iphoneos triple=arm64-apple-ios$IOS ;;
  simulatore) sdk=iphonesimulator triple=arm64-apple-ios$IOS-simulator ;;
  *) echo "uso: ios/ffmpeg.sh iphone|simulatore" >&2; exit 1 ;;
esac
# Se questa ricetta cambia si rifà.
recipe=$(shasum -a 256 < "$0")
[ "$(cat "$out/ricetta" 2>/dev/null)" = "$recipe" ] && exit 0
# Dentro a Xcode queste valgono per l'iPhone, ma configure compila anche pezzi che girano sul Mac.
unset SDKROOT LIBRARY_PATH IPHONEOS_DEPLOYMENT_TARGET
flags="-target $triple -isysroot $(xcrun --sdk $sdk --show-sdk-path)"
clang=$(xcrun --sdk $sdk --find clang)
src=$work/src/$kind
rm -rf "${src:?}" "${out:?}"
mkdir -p "$src"
archive=$work/ffmpeg-$VERSION.tar.xz
[ -f "$archive" ] || { curl -fsSL --retry 3 -o "$archive.part" "https://ffmpeg.org/releases/ffmpeg-$VERSION.tar.xz"; mv "$archive.part" "$archive"; }
echo "$SUM  $archive" | shasum -a 256 -c -
tar -xJf "$archive" -C "$src" --strip-components=1
cd "$src"
./configure --prefix="$out" --target-os=darwin --arch=aarch64 --enable-cross-compile \
  --cc="$clang" --cxx="$clang++" --host-cc=/usr/bin/cc \
  --extra-cflags="$flags" --extra-cxxflags="$flags" --extra-ldflags="$flags" \
  --enable-static --disable-shared --enable-pic --disable-programs --disable-doc --disable-debug --disable-network --disable-autodetect \
  --disable-avdevice --disable-avfilter --enable-swresample --enable-swscale --disable-everything --enable-zlib --enable-neon \
  --enable-decoder=aac,aac_latm,mp3,mp3float,opus,vorbis,flac,alac,ac3,eac3,wmav2,ape,wavpack,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s32le,pcm_f32le,pcm_u8,h264,hevc,vp8,vp9,mjpeg,png \
  --enable-videotoolbox --enable-encoder=aac,h264_videotoolbox \
  --enable-parser=aac,aac_latm,mpegaudio,opus,vorbis,flac,ac3,h264,hevc,vp8,vp9,mjpeg,png \
  --enable-demuxer=mov,matroska,mp3,aac,ogg,flac,wav,aiff,ape,wv,asf,hls,mpegts,image2 \
  --enable-muxer=mp4,ipod,mov,matroska,webm,ogg,opus,mp3,flac \
  --enable-bsf=aac_adtstoasc,h264_metadata,h264_mp4toannexb,hevc_mp4toannexb,extract_extradata,vp9_superframe --enable-protocol=file,pipe,data \
  >configure.log 2>&1 || { tail -40 configure.log ffbuild/config.log >&2; exit 1; }
# Se manca qualcosa di Apple configure lo toglie e basta: meglio accorgersene qui.
grep -q '^#define CONFIG_H264_VIDEOTOOLBOX_ENCODER 1' config_components.h || { echo "FFmpeg senza h264_videotoolbox" >&2; exit 1; }
make -j"${JOBS:-$(sysctl -n hw.ncpu)}" >make.log 2>&1 || { grep -E "error:" make.log >&2 || tail -40 make.log >&2; exit 1; }
make install >/dev/null
cd "$root"
rm -rf "${src:?}"
echo "$recipe" >"$out/ricetta"
