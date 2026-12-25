#!/bin/bash
# Costruisce la FFmpeg ridotta per Android: solo ciò che Kalulu legge e scrive, dentro all'app.
# Uso: android/ffmpeg.sh arm64-v8a|x86_64
set -euo pipefail
VERSION=8.0.1
SUM=05ee0b03119b45c0bdb4df654b96802e909e0a752f72e4fe3794f487229e5a41
abi=$1
root=$(cd "$(dirname "$0")/.." && pwd)
work=$root/target/android
out=$work/ffmpeg/$abi
# Se questa ricetta cambia si rifà.
recipe=$(sha256sum < "$0")
[ "$(cat "$out/ricetta" 2>/dev/null)" = "$recipe" ] && exit 0
ndk=${ANDROID_NDK_HOME:-$HOME/Android/Sdk/ndk/28.2.13676358}
tools=$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin
case $abi in
  arm64-v8a) arch=aarch64 cc=aarch64-linux-android26-clang extra=(--enable-neon) ;;
  x86_64) arch=x86_64 cc=x86_64-linux-android26-clang extra=(--disable-x86asm) ;;
  *) echo "processore sconosciuto: $abi" >&2; exit 1 ;;
esac
mkdir -p "$work/src/$abi"
archive=$work/ffmpeg-$VERSION.tar.xz
[ -f "$archive" ] || { curl -fsSL -o "$archive.part" "https://ffmpeg.org/releases/ffmpeg-$VERSION.tar.xz"; mv "$archive.part" "$archive"; }
echo "$SUM  $archive" | sha256sum -c -
tar -xJf "$archive" -C "$work/src/$abi" --strip-components=1
cd "$work/src/$abi"
./configure --prefix="$out" --target-os=android --arch=$arch --enable-cross-compile \
  --cc="$tools/$cc" --cxx="$tools/$cc++" --ar="$tools/llvm-ar" --ranlib="$tools/llvm-ranlib" --nm="$tools/llvm-nm" --strip="$tools/llvm-strip" \
  --enable-static --disable-shared --enable-pic --disable-programs --disable-doc --disable-debug --disable-network --disable-autodetect \
  --disable-avdevice --disable-avfilter --enable-swresample --enable-swscale --disable-everything --enable-zlib \
  --enable-decoder=aac,aac_latm,mp3,mp3float,opus,vorbis,flac,alac,ac3,eac3,wmav2,ape,wavpack,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s32le,pcm_f32le,pcm_u8,h264,hevc,vp8,vp9,mjpeg,png \
  --enable-jni --enable-mediacodec --enable-encoder=aac,h264_mediacodec \
  --enable-parser=aac,aac_latm,mpegaudio,opus,vorbis,flac,ac3,h264,hevc,vp8,vp9,mjpeg,png \
  --enable-demuxer=mov,matroska,mp3,aac,ogg,flac,wav,aiff,ape,wv,asf,hls,mpegts,image2 \
  --enable-muxer=mp4,ipod,mov,matroska,webm,ogg,opus,mp3,flac \
  --enable-bsf=aac_adtstoasc,h264_metadata,h264_mp4toannexb,hevc_mp4toannexb,extract_extradata,vp9_superframe --enable-protocol=file,pipe,data \
  "${extra[@]}" >configure.log
make -j"${JOBS:-6}" >make.log 2>&1
make install >/dev/null
rm -rf "${work:?}/src/$abi"
echo "$recipe" >"$out/ricetta"
