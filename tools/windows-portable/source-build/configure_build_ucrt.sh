#!/bin/bash
# Cross-link only; never execute target code.
set -euo pipefail
umask 077
base="$(cd -- "$(dirname -- "$0")" && pwd -P)"
source="$base/source/ffmpeg-8.1.4"
build="$base/ucrt-build"
prefix="$base/ucrt-prefix"
compiler="$base/compiler-verify/sysroot"
test -f "$base/compiler-verify/compiler-acquisition-receipt.json"
test "$(sha256sum "$base/inputs/ffmpeg-8.1.4.tar.xz" | cut -d ' ' -f1)" = 8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac
test ! -e "$build" && test ! -e "$prefix"
mkdir "$build" "$prefix"
export PATH="$compiler/usr/bin:/usr/bin:/bin"
export LC_ALL=C LANG=C
export PKG_CONFIG_PATH= PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig"
target=x86_64-w64-mingw32ucrt
test "$(command -v "$target-gcc")" = "$compiler/usr/bin/$target-gcc"
test "$("$target-gcc" -dumpmachine)" = "$target"
# No target execution, only compiler and linker smoke and static PE inspection.
printf '#include <windows.h>\nint main(void){return 0;}\n' > "$build/compiler-smoke.c"
"$target-gcc" "$build/compiler-smoke.c" -o "$build/compiler-smoke.exe"
"$target-objdump" -f "$build/compiler-smoke.exe" > "$base/compiler-smoke-format.txt"
"$target-objdump" -p "$build/compiler-smoke.exe" | grep 'DLL Name:' > "$base/compiler-smoke-imports.txt"
grep -q 'pei-x86-64' "$base/compiler-smoke-format.txt"
grep -Eqi 'api-ms-win-crt|ucrtbase' "$base/compiler-smoke-imports.txt"
if grep -Eqi 'DLL Name: msvcrt.dll' "$base/compiler-smoke-imports.txt";then echo "unexpected MSVCRT smoke import" >&2;exit 1;fi
cd "$build"
"$source/configure" \
 --prefix="$prefix" --arch=x86_64 --target-os=mingw32 --enable-cross-compile \
 --cross-prefix="$target-" --cc="$target-gcc" --x86asmexe=nasm \
 --disable-autodetect --disable-gpl --disable-nonfree --disable-version3 \
 --enable-shared --disable-static --disable-programs --disable-doc --disable-debug \
 --disable-avdevice --disable-pthreads --enable-w32threads \
 --disable-d3d11va --disable-d3d12va --disable-dxva2 \
 --enable-network --enable-schannel --disable-everything \
 --enable-decoder=h264,aac,rawvideo,mpeg4,ass,ssa,subrip,movtext,webvtt \
 --enable-demuxer=mov,matroska,avi,ass,srt,webvtt,aac,mpegts,hls \
 --enable-parser=h264,aac,mpeg4video \
 --enable-protocol=file,pipe,http,httpproxy,https,tcp,tls,crypto,data \
 --enable-filter=aresample,atempo,scale,format,aformat,volume,anull,null \
 --enable-bsf=h264_mp4toannexb,aac_adtstoasc,extract_extradata \
 > "$base/ucrt-configure.log" 2>&1
# Exact actual configured macros, independent of tentative command list.
python3 - "$build" <<'PY'
import pathlib,re,sys
root=pathlib.Path(sys.argv[1])
c=(root/"config.h").read_text();d=(root/"config_components.h").read_text()
def require(text,k,v):
 if not re.search(r"^#define "+k+r" "+str(v)+r"$",text,re.M):raise SystemExit("Required configure macro missing: "+k)
for k,v in {"ARCH_X86_64":1,"CONFIG_GPL":0,"CONFIG_NONFREE":0,"CONFIG_VERSION3":0,"CONFIG_AUTODETECT":0,
            "CONFIG_SHARED":1,"CONFIG_STATIC":0,"CONFIG_AVDEVICE":0,"CONFIG_NETWORK":1,
            "CONFIG_AVCODEC":1,"CONFIG_AVFORMAT":1,"CONFIG_AVFILTER":1,
            "CONFIG_AVUTIL":1,"CONFIG_SWRESAMPLE":1,"CONFIG_SWSCALE":1,"CONFIG_SCHANNEL":1,
            "HAVE_W32THREADS":1,"HAVE_PTHREADS":0,"CONFIG_D3D11VA":0,"CONFIG_D3D12VA":0,"CONFIG_DXVA2":0}.items():require(c,k,v)
for k in ["H264_DECODER","AAC_DECODER","RAWVIDEO_DECODER","MPEG4_DECODER","ASS_DECODER","SUBRIP_DECODER",
          "MOVTEXT_DECODER","WEBVTT_DECODER","MOV_DEMUXER","MATROSKA_DEMUXER","AVI_DEMUXER","HLS_DEMUXER",
          "FILE_PROTOCOL","HTTP_PROTOCOL","HTTPS_PROTOCOL","TCP_PROTOCOL","TLS_PROTOCOL",
          "ARESAMPLE_FILTER","SCALE_FILTER","ATEMPO_FILTER"]:require(d,"CONFIG_"+k,1)
print("actual cross-UCRT configure macro gate passed")
PY
timeout 720 /usr/bin/make -j3 > "$base/ucrt-build.log" 2>&1
timeout 120 /usr/bin/make install > "$base/ucrt-install.log" 2>&1
# Only static PE metadata and hashes, no execution or package assembly.
python3 - "$prefix" "$base" "$target-objdump" <<'PY'
import pathlib,subprocess,re,hashlib,json,sys
prefix,base=map(pathlib.Path,sys.argv[1:3])
objdump=sys.argv[3]
dlls=sorted((prefix/"bin").glob("*.dll"))
expected={"avcodec-62.dll","avformat-62.dll","avfilter-11.dll","avutil-60.dll","swscale-9.dll","swresample-6.dll"}
if {p.name for p in dlls}!=expected:raise SystemExit("unexpected cross-linked DLL set")
rows=[]
for p in dlls:
    file=subprocess.check_output([objdump,"-f",str(p)],text=True)
    assert "pei-x86-64" in file
    meta=subprocess.check_output([objdump,"-p",str(p)],text=True)
    imports=sorted(set(re.findall(r"DLL Name:\s*(\S+)",meta,re.I)))
    assert not any(n.lower()=="msvcrt.dll" for n in imports)
    with p.open("rb") as f:digest=hashlib.file_digest(f,"sha256").hexdigest()
    rows.append({"name":p.name,"bytes":p.stat().st_size,"sha256":digest,"format":"pei-x86-64","static_import_names":imports})
r={"scope":"actual cross-linked UCRT64 FFmpeg DLL metadata only, never executed or packaged","dlls":rows}
(base/"ucrt-dll-receipt.json").write_text(json.dumps(r,sort_keys=True,indent=2)+"\n")
print("actual cross-linked x64 UCRT FFmpeg DLLs",len(rows))
PY
