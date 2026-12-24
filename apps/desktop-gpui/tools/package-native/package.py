#!/usr/bin/env python3
"""Build a local installer from explicit Nuvio GPUI artifacts; never build or publish."""
import argparse
import hashlib
from pathlib import Path
import plistlib
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[4]
ICONS = ROOT / "apps/desktop-gpui/assets/icons"
VERSION = tomllib.loads((ROOT / "apps/desktop-gpui/Cargo.toml").read_text())["package"]["version"]
APP = "io.github.kernexshadow.NuvioGPUI"
SCHEME = "nuvio-gpui"
NAME = "Nuvio GPUI"


def run(*args, **kwargs):
    return subprocess.run(args, check=True, text=True, **kwargs)


def output(*args):
    return run(*args, capture_output=True).stdout


def artifact(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"Expected an explicit regular artifact: {path}")
    return path.resolve()


def put(src, dst, mode=0o644):
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dst)
    dst.chmod(mode)


def write(dst, content):
    dst.parent.mkdir(parents=True, exist_ok=True)
    dst.write_text(content, encoding="utf-8")
    dst.chmod(0o644)


def elf_arch(binary):
    with binary.open("rb") as stream:
        header = stream.read(20)
    if header[:6] != b"\x7fELF\x02\x01" or len(header) != 20:
        raise ValueError("Linux expects a little-endian 64-bit ELF executable.")
    arch = {62: "amd64", 183: "arm64"}.get(struct.unpack_from("<H", header, 18)[0])
    if not arch:
        raise ValueError("Linux artifacts must target amd64 or arm64.")
    return arch


def linux(a, stage, target):
    binary = artifact(a.binary)
    arch = elf_arch(binary)
    if "interpreter:" not in output("readelf", "-lW", binary):
        raise ValueError("Provide a dynamically linked GNU/Linux executable.")
    versions = re.findall(r"Name: GLIBC_(\d+)\.(\d+)(?:\.(\d+))?\b",
                          output("readelf", "--version-info", "-W", binary))
    if not versions:
        raise ValueError("Cannot determine the linked glibc ABI.")
    glibc = max(tuple(int(n or 0) for n in version) for version in versions)
    version = ".".join(map(str, glibc[:2] if glibc[2] == 0 else glibc))
    shared = {
        "libc.so.6": None, "libm.so.6": None, "libdl.so.2": None, "libpthread.so.0": None,
        "librt.so.1": None, "ld-linux-x86-64.so.2": None, "ld-linux-aarch64.so.1": None,
        "libxcb.so.1": "libxcb1", "libxkbcommon.so.0": "libxkbcommon0",
        "libxkbcommon-x11.so.0": "libxkbcommon-x11-0", "libdbus-1.so.3": "libdbus-1-3",
        "libgcc_s.so.1": "libgcc-s1", "libwayland-client.so.0": "libwayland-client0",
        "libfontconfig.so.1": "libfontconfig1", "libX11.so.6": "libx11-6",
        "libasound.so.2": "libasound2t64 | libasound2", "libvulkan.so.1": "libvulkan1",
        "libudev.so.1": "libudev1",
    }
    sonames = set(re.findall(r"Shared library: \[([^\]]+)\]", output("readelf", "-dW", binary)))
    if unknown := sonames - shared.keys():
        raise ValueError(f"Unmapped linked libraries: {', '.join(sorted(unknown))}")
    deps = {f"libc6 (>= {version})", "libmpv2", "libvulkan1", "libfontconfig1"}
    deps.update(shared[n] for n in sonames if shared[n])
    put(binary, stage / "usr/bin/nuvio-gpui", 0o755)
    put(ICONS / "icon.png", stage / f"usr/share/icons/hicolor/512x512/apps/{APP}.png")
    put(ROOT / "LICENSE", stage / "usr/share/doc/nuvio-gpui/copyright")
    desktop = (
        f"[Desktop Entry]\nType=Application\nName={NAME}\nComment=Browse and play media\n"
        f"Exec=nuvio-gpui %f\nIcon={APP}\nTerminal=false\n"
        "Categories=AudioVideo;Video;Player;\nMimeType=video/mp4;video/x-matroska;video/webm;\n"
    )
    write(stage / f"usr/share/applications/{APP}.desktop", desktop)
    if a.enable_protocol:
        write(stage / f"usr/share/applications/{APP}.url.desktop", (
            f"[Desktop Entry]\nType=Application\nName={NAME} (link handler)\n"
            f"Exec=nuvio-gpui --open-uri %u\nIcon={APP}\nNoDisplay=true\nTerminal=false\n"
            f"MimeType=x-scheme-handler/{SCHEME};\n"
        ))
    size = sum(path.stat().st_size for path in stage.rglob("*") if path.is_file())
    write(stage / "DEBIAN/control", (
        f"Package: nuvio-gpui\nVersion: {VERSION}\nSection: video\nPriority: optional\n"
        f"Architecture: {arch}\nMaintainer: {a.maintainer}\nInstalled-Size: {(size + 1023) // 1024}\n"
        f"Depends: {', '.join(sorted(deps))}\nRecommends: mesa-vulkan-drivers\n"
        "Description: Nuvio GPUI native desktop frontend\n"
        " Separate local desktop package; it does not replace Nuvio Desktop RS.\n"
    ))
    dest = target / f"nuvio-gpui_{VERSION}_{arch}.deb"
    for entry in sorted((stage / "usr/share/applications").glob("*.desktop")):
        run("desktop-file-validate", entry)
    run("dpkg-deb", "--root-owner-group", "--build", stage, dest)
    return dest


def pe_machine(path, dll):
    with path.open("rb") as stream:
        h = stream.read(64)
        if len(h) != 64 or h[:2] != b"MZ":
            raise ValueError(f"Expected a PE executable or DLL: {path.name}")
        stream.seek(struct.unpack_from("<I", h, 60)[0])
        h = stream.read(24)
    if len(h) != 24 or h[:4] != b"PE\0\0":
        raise ValueError(f"Invalid PE header: {path.name}")
    machine = struct.unpack_from("<H", h, 4)[0]
    if bool(struct.unpack_from("<H", h, 22)[0] & 0x2000) != dll:
        raise ValueError(f"Unexpected PE artifact kind: {path.name}")
    return machine


# Inbox Windows 10/11 modules relevant to GPUI and ordinary media runtimes.
# An unrecognized name is not looked up on the build host or silently bundled.
WINDOWS_INBOX = frozenset("""
    advapi32 avicap32 avrt bcrypt bcryptprimitives cabinet cfgmgr32 clbcatq comctl32
    comdlg32 combase credui crypt32 cryptnet cryptui d2d1 d3d9 d3d11 d3d12
    d3dcompiler_47 dbghelp dcomp dnsapi dsound dwmapi dwrite dxcore dxgi
    gdi32 gdi32full hid imm32 iphlpapi kernel32 kernelbase ksuser mf
    mfplat mfreadwrite mmdevapi mpr msvcrt mswsock ncrypt netapi32
    normaliz ntdll ole32 oleacc oleaut32 opengl32 powrprof propsys psapi
    rasapi32 rpcrt4 secur32 setupapi shcore shell32 shlwapi sspicli
    ucrtbase user32 userenv usp10 uxtheme version windowscodecs winhttp wininet winmm
    winspool wintrust wldap32 ws2_32 wsock32 wtsapi32
""".split())
WINDOWS_API_SET = re.compile(r"(?:api|ext)-ms-win-[a-z0-9-]+-l[0-9]+-[0-9]+-[0-9]+\.dll")
DLL_NAME = re.compile(r"[a-z0-9][a-z0-9._+-]{0,122}\.dll")


def windows_inbox_import(name):
    return (name == "winspool.drv" or name.removesuffix(".dll") in WINDOWS_INBOX
            or WINDOWS_API_SET.fullmatch(name) is not None)


def pe_imports(path):
    """Read PE32+ normal and RVA-based delay-load module names without loading any PE."""
    with path.open("rb") as stream:
        file_size = path.stat().st_size

        def bad(detail):
            return ValueError(f"{path.name}: invalid PE import metadata ({detail})")

        def read(offset, length):
            if offset < 0 or length < 0 or offset + length > file_size:
                raise bad("file offset")
            stream.seek(offset)
            data = stream.read(length)
            if len(data) != length:
                raise bad("truncated file")
            return data

        def u32(data, offset):
            return struct.unpack_from("<I", data, offset)[0]

        dos = read(0, 64)
        if dos[:2] != b"MZ" or u32(dos, 60) < 64:
            raise bad("DOS header")
        pe_offset = u32(dos, 60)
        header = read(pe_offset, 24)
        if header[:4] != b"PE\0\0":
            raise bad("PE signature")
        sections = struct.unpack_from("<H", header, 6)[0]
        optional_size = struct.unpack_from("<H", header, 20)[0]
        if not (1 <= sections <= 96 and 112 <= optional_size <= 4096):
            raise bad("section or optional header size")
        optional = read(pe_offset + 24, optional_size)
        if optional[:2] != b"\x0b\x02":
            raise bad("not a PE32+ image")
        directories = u32(optional, 108)
        if directories > 16 or 112 + directories * 8 > optional_size:
            raise bad("data directory count")
        section_offset = pe_offset + 24 + optional_size
        size_of_headers = u32(optional, 60)
        if not section_offset + sections * 40 <= size_of_headers <= file_size:
            raise bad("header extent")
        section_data = read(section_offset, sections * 40)
        spans = []
        for idx in range(sections):
            _, start, raw_size, file_offset = struct.unpack_from("<IIII", section_data, idx * 40 + 8)
            if raw_size:
                if file_offset < size_of_headers or file_offset + raw_size > file_size or start + raw_size > 2**32:
                    raise bad("section raw bounds")
                spans.append((start, raw_size, file_offset))

        def mapped(rva, needed):
            matches = [(pos + rva - start, size - (rva - start)) for start, size, pos in spans
                       if start <= rva < start + size]
            if len(matches) != 1 or matches[0][1] < needed:
                raise bad("unbacked or ambiguous RVA")
            return matches[0]

        def dll_at(rva):
            offset, available = mapped(rva, 1)
            raw = read(offset, min(available, 128))
            name, marker, _ = raw.partition(b"\0")
            if not marker:
                raise bad("unterminated module name")
            name = name.decode("ascii", errors="replace").lower()
            if name != "winspool.drv" and DLL_NAME.fullmatch(name) is None:
                raise bad("module name is not a plain DLL basename")
            return name

        imports = set()
        # IMAGE_DIRECTORY_ENTRY_IMPORT and IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT.
        for index, stride, name_offset in ((1, 20, 12), (13, 32, 4)):
            if index >= directories:
                continue
            rva, size = struct.unpack_from("<II", optional, 112 + 8 * index)
            if not rva and not size:
                continue
            if not rva or not stride <= size <= 1024 * 1024:
                raise bad("descriptor directory extent")
            offset, _ = mapped(rva, size)
            table = read(offset, size)
            for i in range(0, min(len(table) // stride, 4096) * stride, stride):
                descriptor = table[i:i + stride]
                if not any(descriptor):
                    break
                if index == 13 and u32(descriptor, 0) != 1:
                    raise bad("unsupported delay import attributes (expected RVAs)")
                imports.add(dll_at(u32(descriptor, name_offset)))
            else:
                raise bad("descriptor terminator missing")
        return imports


def validate_windows_imports(binary, runtime):
    """Every selected non-inbox import must be adjacent; never discover or copy extra DLLs."""
    provided = {name for name, _ in runtime}
    if inbox := sorted(name for name in provided if windows_inbox_import(name)):
        raise ValueError(f"Do not bundle Windows inbox/API-set DLL names: {', '.join(inbox)}")
    for image in [binary, *(path for _, path in runtime)]:
        missing = sorted(name for name in pe_imports(image) if not windows_inbox_import(name) and name not in provided)
        if missing:
            raise ValueError(f"{image.name} requires unstaged Windows DLL(s): {', '.join(missing)}")


def windows(a, stage, target):
    binary = artifact(a.binary)
    machine = pe_machine(binary, False)
    arch = {0x8664: "x64", 0xaa64: "arm64"}.get(machine)
    if not arch:
        raise ValueError("Windows artifacts must target x64 or arm64.")
    known = set()
    runtime = []
    if not a.runtime or not a.runtime_license:
        raise ValueError("Explicit Windows libmpv DLL(s) and their runtime notices are required.")
    for given in a.runtime:
        src = artifact(given)
        lower = src.name.lower()
        if DLL_NAME.fullmatch(lower) is None or lower in known or pe_machine(src, True) != machine:
            raise ValueError(f"Wrong-architecture, unsafe or duplicate DLL: {src.name}")
        known.add(lower)
        runtime.append((lower, src))
    if len({"libmpv-2.dll", "mpv-2.dll"} & known) != 1:
        raise ValueError("Select exactly one adjacent libmpv-2.dll or mpv-2.dll.")
    notices = artifact(a.runtime_license)
    # Check the explicit transitive closure before staging files or starting NSIS.
    validate_windows_imports(binary, runtime)
    put(binary, stage / "nuvio-gpui.exe", 0o755)
    put(ROOT / "LICENSE", stage / "LICENSE.txt")
    put(ICONS / "icon.ico", stage / "icon.ico")
    files = ["nuvio-gpui.exe", "LICENSE.txt", "icon.ico"]
    for lower, src in sorted(runtime):
        put(src, stage / lower)
        files.append(lower)
    put(notices, stage / "RuntimeNotices.txt")
    files.append("RuntimeNotices.txt")
    # Files are deliberately enumerated. Never include a directory or recursively delete one.
    installs = "\n".join(f'  File "{name}"' for name in files)
    removals = "\n".join(f'  Delete "$INSTDIR\\{name}"' for name in files)
    command = r'$\"$INSTDIR\nuvio-gpui.exe$\" --open-uri $\"%1$\"'
    sep = chr(92)
    uninstall_key = sep.join(("Software", "Microsoft", "Windows", "CurrentVersion", "Uninstall", APP))
    quote = '$' + sep + '"'
    uninstall_cmd = quote + '$INSTDIR' + sep + 'Uninstall.exe' + quote
    protocol = "" if not a.enable_protocol else f"""
Section /o "Handle {SCHEME} links" Protocol
  WriteRegStr HKCU "Software\\Classes\\{SCHEME}" "" "URL:Nuvio GPUI"
  WriteRegStr HKCU "Software\\Classes\\{SCHEME}" "URL Protocol" ""
  WriteRegStr HKCU "Software\\Classes\\{SCHEME}\\shell\\open\\command" "" "{command}"
SectionEnd
"""
    protocol_cleanup = "" if not a.enable_protocol else f"""
  ReadRegStr $0 HKCU "Software\\Classes\\{SCHEME}\\shell\\open\\command" ""
  StrCmp $0 "{command}" 0 +2
  DeleteRegKey HKCU "Software\\Classes\\{SCHEME}"
"""
    script = f'''Unicode true
Name "{NAME}"
OutFile "NuvioGPUI-Setup.exe"
Icon "icon.ico"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\\Programs\\NuvioGPUI"
Page directory
Page components
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
Section "{NAME}" Core
  SectionIn RO
  IfFileExists "$INSTDIR{sep}*.*" 0 +3
  MessageBox MB_ICONSTOP "Choose a new folder. Uninstall any previous Nuvio GPUI build first." /SD IDOK
  Abort
  SetOutPath "$INSTDIR"
{installs}
  WriteUninstaller "$INSTDIR\\Uninstall.exe"
  WriteRegStr HKCU "{uninstall_key}" "DisplayName" "{NAME}"
  WriteRegStr HKCU "{uninstall_key}" "DisplayVersion" "{VERSION}"
  WriteRegStr HKCU "{uninstall_key}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "{uninstall_key}" "UninstallString" "{uninstall_cmd}"
  CreateShortcut "$SMPROGRAMS\\Nuvio GPUI.lnk" "$INSTDIR\\nuvio-gpui.exe" "" "$INSTDIR\\icon.ico"
SectionEnd
{protocol}
Section "Uninstall"
{protocol_cleanup}
  ReadRegStr $0 HKCU "{uninstall_key}" "InstallLocation"
  StrCmp $0 "$INSTDIR" 0 +2
  DeleteRegKey HKCU "{uninstall_key}"
  Delete "$SMPROGRAMS\\Nuvio GPUI.lnk"
{removals}
  Delete "$INSTDIR\\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
'''
    write(stage / "installer.nsi", script)
    run(a.makensis, "installer.nsi", cwd=stage)
    dest = target / f"NuvioGPUI-{VERSION}-{arch}-Setup.exe"
    put(stage / "NuvioGPUI-Setup.exe", dest, 0o755)
    return dest


def validate_macho_links(path, names, exe_rpaths=(), dylib=False):
    """Require system paths or links resolved by our exact flat adjacent runtime layout."""
    commands = output("otool", "-l", path)
    rpaths = set(re.findall(r"^\s*cmd LC_RPATH\s*\n\s*cmdsize [0-9]+\s*\n\s*path (.*?) \(offset", commands, re.M))
    ids = set(output("otool", "-D", path).splitlines()[1:]) if dylib else set()
    for line in output("otool", "-L", path).splitlines():
        if " (compatibility version" not in line:
            continue
        dep = line.split(" (compatibility version", 1)[0].strip()
        if dep in ids or dep.startswith(("/System/Library/", "/usr/lib/")):
            continue
        prefix, _, base = dep.partition("/")
        if "/" not in base and base in names:
            if prefix in {"@loader_path", "@executable_path"}:
                continue
            if prefix == "@rpath" and (set(exe_rpaths) | rpaths) & {"@loader_path", "@executable_path"}:
                continue
        raise ValueError(f"{path.name} requires an unstaged or nonportable dylib: {dep}")
    return rpaths


def mac(a, stage, target):
    if sys.platform != "darwin":
        raise ValueError("Build the app bundle and disk image on macOS with Apple tools.")
    binary = artifact(a.binary)
    arches = output("lipo", "-archs", binary).strip().split()
    if not arches or not set(arches) <= {"x86_64", "arm64"}:
        raise ValueError("Expected macOS x86_64, arm64, or universal Mach-O.")
    bundle = stage / f"{NAME}.app"
    contents = bundle / "Contents"
    put(binary, contents / "MacOS/nuvio-gpui", 0o755)
    put(ICONS / "icon.icns", contents / "Resources/NuvioGPUI.icns")
    put(ROOT / "LICENSE", contents / "Resources/LICENSE.txt")
    # Runtime filenames are explicitly enumerated and adjacent to the program for its loader.
    names = set()
    for given in a.runtime:
        src = artifact(given)
        if not re.fullmatch(r"[a-zA-Z0-9._+-]+\.dylib", src.name) or src.name in names:
            raise ValueError(f"Invalid or duplicate Mach-O runtime name: {src.name}")
        if not set(arches) <= set(output("lipo", "-archs", src).split()):
            raise ValueError(f"Runtime does not cover every app architecture: {src.name}")
        put(src, contents / "MacOS" / src.name)
        names.add(src.name)
    if a.runtime and not ({"libmpv.2.dylib", "libmpv.dylib"} & names):
        raise ValueError("Select a libmpv dylib as well as companion dylibs.")
    if names and not a.runtime_license:
        raise ValueError("Supply the notices for the bundled runtime.")
    if a.runtime_license:
        put(artifact(a.runtime_license), contents / "Resources/RuntimeNotices.txt")
    info = {
        "CFBundleIdentifier": APP, "CFBundleName": NAME, "CFBundleDisplayName": NAME,
        "CFBundleExecutable": "nuvio-gpui", "CFBundleIconFile": "NuvioGPUI",
        "CFBundlePackageType": "APPL", "CFBundleShortVersionString": VERSION,
        "CFBundleVersion": VERSION, "NSHighResolutionCapable": True,
    }
    if a.enable_protocol:
        info["CFBundleURLTypes"] = [{
            "CFBundleURLName": APP,
            "CFBundleTypeRole": "Viewer",
            "CFBundleURLSchemes": [SCHEME],
        }]
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    exe_rpaths = validate_macho_links(contents / "MacOS/nuvio-gpui", names)
    for lib in sorted(names):
        validate_macho_links(contents / "MacOS" / lib, names, exe_rpaths, dylib=True)
    if a.bundle_only:
        dest = target / bundle.name
        shutil.copytree(bundle, dest)
        return dest
    dest = target / f"NuvioGPUI-{VERSION}-{'universal' if len(arches)>1 else arches[0]}.dmg"
    run("hdiutil", "create", "-volname", NAME, "-srcfolder", stage, "-format", "UDZO", dest)
    return dest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=("linux", "windows", "macos"))
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path,
                        help="New directory for package output; must not already exist.")
    parser.add_argument("--maintainer", default="Local Nuvio GPUI Build <local@invalid.example>")
    parser.add_argument("--runtime", action="append", type=Path, default=[])
    parser.add_argument("--runtime-license", type=Path)
    parser.add_argument("--enable-protocol", action="store_true")
    parser.add_argument("--makensis", default="makensis")
    parser.add_argument("--bundle-only", action="store_true")
    a = parser.parse_args()
    try:
        if not re.fullmatch(r"[A-Za-z0-9 ._+@<>-]{1,125}", a.maintainer):
            raise ValueError("Invalid maintainer field.")
        if a.platform != "macos" and a.bundle_only:
            raise ValueError("--bundle-only is macOS-only.")
        if a.platform == "linux" and (a.runtime or a.runtime_license):
            raise ValueError("Linux supplies the runtime exclusively through package dependencies.")
        binary = artifact(a.binary)
        if a.output.exists() or a.output.is_symlink():
            raise ValueError("Output directory already exists.")
        parent = a.output.absolute().parent
        parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix=".nuvio-package-", dir=parent) as tmp:
            root = Path(tmp)
            stage, target = root / "stage", root / "result"
            stage.mkdir(mode=0o755)
            target.mkdir(mode=0o755)
            dest = {"linux": linux, "windows": windows, "macos": mac}[a.platform](a, stage, target)
            if dest.is_file():
                write(target / "SHA256SUMS", f"{sha256(dest)}  {dest.name}\n")
            write(target / "input.sha256", f"{sha256(binary)}  nuvio-gpui (selected input)\n")
            if a.output.exists() or a.output.is_symlink():
                raise ValueError("Output directory appeared during packaging.")
            target.rename(a.output)
        print(a.output / dest.name)
    except (OSError, ValueError, subprocess.CalledProcessError) as err:
        parser.exit(1, f"Packaging failed: {err}\n")


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


if __name__ == "__main__":
    main()
