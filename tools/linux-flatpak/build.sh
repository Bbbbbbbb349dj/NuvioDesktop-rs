#!/usr/bin/env bash
# Package a trusted, locally built Tauri .deb as a private unsigned test bundle.
set -euo pipefail
export LC_ALL=C
die() { printf '%s\n' "$*" >&2; exit 1; }
[[ $# == 2 ]] || die "Usage: $0 INPUT.deb OUTPUT.flatpak | $0 --check INPUT.deb"
here=$(cd -- "$(dirname -- "$0")" && pwd)
id=com.nuvio.desktoprs
check=false
if [[ $1 == --check ]]; then
    check=true
    deb=$(realpath -e -- "$2")
else
    deb=$(realpath -e -- "$1")
    output=$(realpath -m -- "$2")
    [[ $output == *.flatpak && ! -e $output ]] || die "Choose a new .flatpak output path"
    # RLX-06: the sources of every module built into the bundle (libmpv, FFmpeg, libass,
    # libplacebo) travel with it as a separate runtime bundle.
    sources=${output%.flatpak}.Sources.flatpak
    [[ ! -e $sources ]] || die "Choose an output path whose .Sources.flatpak does not exist"
fi

[[ $(dpkg-deb -f "$deb" Architecture) == amd64 ]] || die "Expected an amd64 Debian package"
work=$(mktemp -d)
work=$(realpath -e -- "$work")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
# Extract data only. Never install the .deb or run its maintainer scripts.
dpkg-deb -x "$deb" unpacked
binary=unpacked/usr/bin/nuvio-desktop
[[ -x $binary && ! -L $binary ]] || die "Missing nuvio-desktop executable"
readelf -h "$binary" > elf-header
grep -q 'Machine:.*X86-64' elf-header || die "Expected an x86-64 Linux ELF"
src=unpacked/usr/lib/Nuvio-rs
dst=payload/lib/Nuvio-rs
mkdir -p payload/bin "$dst/controller"
mv "$binary" payload/bin/nuvio-desktop
cp -a "$src"/{player-ui,player-ui-fonts,licenses} "$dst/"
cp -a "$src/controller/audio" "$dst/controller/"
# The Usenet engine executable (`tauri.linux.conf.json`); the app refuses one without the x bit.
[[ -x $src/binaries/nuvio-usenet && ! -L $src/binaries/nuvio-usenet ]] || die "Missing executable Usenet engine"
install -Dm755 "$src/binaries/nuvio-usenet" "$dst/binaries/nuvio-usenet"
if [[ -f $src/gstreamer-1.0/libgsttauriasset.so ]]; then
    install -Dm755 "$src/gstreamer-1.0/libgsttauriasset.so" "$dst/gstreamer-1.0/libgsttauriasset.so"
fi
[[ -s $dst/player-ui/controls.html && -s $dst/player-ui/controls.js &&
   -s $dst/player-ui-fonts/jetbrains_sans_regular.ttf &&
   -s $dst/controller/audio/select.wav ]] || die "Incomplete bundled UI, fonts or controller audio"
[[ -z $(find "$dst" -type l -print -quit) ]] || die "Unexpected symlink in bundled resources"
install -Dm644 "$here/../../LICENSE" "payload/share/licenses/$id/LICENSE"
install -Dm644 "$here/../../apps/desktop/src-tauri/icons/128x128.png" \
    "payload/share/icons/hicolor/128x128/apps/$id.png"
install -Dm644 "$here/$id.desktop" "payload/share/applications/$id.desktop"
desktop-file-validate "payload/share/applications/$id.desktop"
cp "$here/$id.yml" .
flatpak-builder --show-manifest "$id.yml" > normalized.json
if $check; then
    echo "Validated x86-64 ELF, Tauri resource layout, desktop entry and Flatpak manifest (no SDK build)."
    exit 0
fi

[[ $(flatpak --default-arch) == x86_64 ]] || die "Build this bundle on an x86-64 Linux host"
# --bundle-sources exports "$id.Sources", a runtime with every module's source as built.
flatpak-builder --user --arch=x86_64 --sandbox --disable-rofiles-fuse --bundle-sources \
    --default-branch=test --repo=repo build "$id.yml"
flatpak build-bundle --arch=x86_64 repo "$output" "$id" test
flatpak build-bundle --arch=x86_64 --runtime repo "$sources" "$id.Sources" test
sha256sum "$output" "$sources"
