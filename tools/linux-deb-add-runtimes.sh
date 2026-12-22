#!/usr/bin/env bash
# Add the pinned optional native runtimes to a built Linux .deb: the P2P engine
# (`libnuvio_engine.so`, NuvioEngine 0.1.9, API 3, from the Compose reference) in
# `/usr/lib/Nuvio-rs/binaries/` and the sherpa-onnx 1.13.8 runtime (`libsherpa-onnx-c-api.so`,
# `libonnxruntime.so`) in `/usr/lib/Nuvio-rs/audiosync-runtime/`, where release builds look for
# them (docs/linux.md, "Optional native engines"). The official Linux app ships both inside its
# jars. The app executable and every other file stay byte-identical. Nothing is downloaded: pass
# the trusted files; their SHA-256 must match the pins below.
#
#   tools/linux-deb-add-runtimes.sh IN.deb libnuvio_engine.so \
#     sherpa-onnx-v1.13.8-linux-x64-shared-no-tts-lib.tar.bz2 OUT.deb
set -euo pipefail
export LC_ALL=C
die() { printf '%s\n' "$*" >&2; exit 1; }
[[ $# == 4 ]] || die "Usage: $0 IN.deb libnuvio_engine.so SHERPA.tar.bz2 OUT.deb"

engine_sha=5aafc4cd8bbe862444a175b77d0cc4ef2bd99583069034d35870cfa6ccf8dedf
sherpa_sha=bf2d998c8b07012cd5098f3b92673bc1333fd9b927767d7cb664be8190d8bc0b
sherpa_dir=sherpa-onnx-v1.13.8-linux-x64-shared-no-tts-lib/lib

in=$(realpath -e -- "$1")
engine=$(realpath -e -- "$2")
sherpa=$(realpath -e -- "$3")
out=$(realpath -m -- "$4")
[[ $out == *.deb && ! -e $out ]] || die "Choose a new .deb output path"
[[ $(sha256sum < "$engine" | cut -d' ' -f1) == "$engine_sha" ]] || die "libnuvio_engine.so does not match the pin"
[[ $(sha256sum < "$sherpa" | cut -d' ' -f1) == "$sherpa_sha" ]] || die "The sherpa-onnx archive does not match the pin"
[[ $(dpkg-deb -f "$in" Architecture) == amd64 ]] || die "Expected an amd64 Debian package"

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
dpkg-deb -R "$in" "$work/pkg"
lib=$work/pkg/usr/lib/Nuvio-rs
[[ -x $work/pkg/usr/bin/nuvio-desktop && -d $lib/binaries ]] || die "Unexpected package layout"
[[ ! -e $lib/binaries/libnuvio_engine.so && ! -e $lib/audiosync-runtime ]] || die "The package already has the runtimes"
tar -xjf "$sherpa" -C "$work" "$sherpa_dir/libsherpa-onnx-c-api.so" "$sherpa_dir/libonnxruntime.so"
install -m644 "$engine" "$lib/binaries/libnuvio_engine.so"
install -d -m755 "$lib/audiosync-runtime"
install -m644 "$work/$sherpa_dir/libsherpa-onnx-c-api.so" "$work/$sherpa_dir/libonnxruntime.so" \
    "$lib/audiosync-runtime/"
(cd "$work/pkg" && find usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums)
size=$(du -sk --exclude=DEBIAN "$work/pkg" | cut -f1)
sed -i "s/^Installed-Size: .*/Installed-Size: $size/" "$work/pkg/DEBIAN/control"
dpkg-deb --root-owner-group -Zgzip --build "$work/pkg" "$out" > /dev/null
sha256sum "$out"
