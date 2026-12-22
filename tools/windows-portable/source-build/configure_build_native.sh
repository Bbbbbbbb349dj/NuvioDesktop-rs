#!/bin/bash
# Bounded preliminary Linux-only authenticated-source media core build.
set -euo pipefail
umask 077
base="$(cd -- "$(dirname -- "$0")" && pwd -P)"
source="$base/source/ffmpeg-8.1.4"
build="$base/native-build"
prefix="$base/native-prefix"
# Verify the exact authenticated original source archive before the local trial.
expected=8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac
actual="$(sha256sum "$base/inputs/ffmpeg-8.1.4.tar.xz" | cut -d ' ' -f1)"
test "$actual" = "$expected"
test -f "$base/ffmpeg-source-receipt.json"
test ! -e "$build" && test ! -e "$prefix"
mkdir "$build" "$prefix"
cd "$build"
export LC_ALL=C LANG=C
export PKG_CONFIG_PATH= PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig"
export CC=/usr/bin/gcc CXX=/usr/bin/g++
"$source/configure" \
 --prefix="$prefix" --arch=x86_64 --target-os=linux \
 --cc=/usr/bin/gcc --cxx=/usr/bin/g++ \
 --disable-autodetect --disable-gpl --disable-nonfree --disable-version3 \
 --enable-shared --disable-static --disable-programs --disable-doc --disable-debug \
 --disable-avdevice --disable-x86asm --disable-network --disable-everything \
 --enable-decoder=h264,aac,rawvideo,mpeg4,ass,ssa,subrip,movtext,webvtt \
 --enable-demuxer=mov,matroska,avi,ass,srt,webvtt,aac,mpegts \
 --enable-parser=h264,aac,mpeg4video \
 --enable-protocol=file,pipe \
 --enable-filter=aresample,atempo,scale,format,aformat,volume,anull,null \
 --enable-bsf=h264_mp4toannexb,aac_adtstoasc,extract_extradata \
 > "$base/native-configure.log" 2>&1
# Fail before build if a requested decoder or license profile is absent.
python3 - "$build" <<'PY'
import pathlib,re,sys
root=pathlib.Path(sys.argv[1])
def read(name):return (root/name).read_text()
c=read("config.h"); d=read("config_components.h")
def require(text,k,v):
 if not re.search(r"^#define "+k+r" "+str(v)+r"$",text,re.M):raise SystemExit("Required configure macro missing: "+k)
for k,v in {"CONFIG_GPL":0,"CONFIG_NONFREE":0,"CONFIG_VERSION3":0,"CONFIG_AUTODETECT":0,
            "CONFIG_SHARED":1,"CONFIG_STATIC":0,"CONFIG_AVDEVICE":0,"CONFIG_NETWORK":0,
            "CONFIG_AVCODEC":1,"CONFIG_AVFORMAT":1,"CONFIG_AVFILTER":1,
            "CONFIG_AVUTIL":1,"CONFIG_SWRESAMPLE":1,"CONFIG_SWSCALE":1}.items():require(c,k,v)
for k in ["H264_DECODER","AAC_DECODER","RAWVIDEO_DECODER","MPEG4_DECODER","ASS_DECODER","SUBRIP_DECODER",
          "MOVTEXT_DECODER","WEBVTT_DECODER","MOV_DEMUXER","MATROSKA_DEMUXER","AVI_DEMUXER",
          "FILE_PROTOCOL","ARESAMPLE_FILTER","SCALE_FILTER","ATEMPO_FILTER"]:require(d,"CONFIG_"+k,1)
print("native configure macro gate passed")
PY
timeout 720 /usr/bin/make -j3 > "$base/native-build.log" 2>&1
timeout 120 /usr/bin/make install > "$base/native-install.log" 2>&1
printf 'Authenticated source native six-library preliminary build and install passed\n'
