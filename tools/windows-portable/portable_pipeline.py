#!/usr/bin/env python3
"""Future explicitly authorized disposable Windows runner only.

No downloads/installs, no auto approval/upload. The existing audit module
supplies exact static import parsing, package signature and installed-byte
verification. Release output requires independently reviewed exact source and
runtime manifests and actual clean release process/window/media probes.
"""
import argparse
from contextlib import ExitStack
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile

# The audit module has no global-prefix default or standalone installation path.
import audit as a
import prepare_runtime as replay
import codec_fixture as codec
import static_provider as static
import sidecar_contract as sidecars
import stored_codec_fixture as stored
import portable_fixture_pack as pack
import source_built_provider as built

FIXTURE_SHA256 = "e6c8aabaaed5e044185adf9013e5876b65c063a5da6bd2a8472c0f6a4138701e"

HEX = re.compile(r"[a-f0-9]{64}")
SAFE_FILE = re.compile(r"[A-Za-z0-9][A-Za-z0-9_.+-]{0,180}")
SOURCE_URL = re.compile(r"https://(?:mirror|repo)[.]msys2[.]org/mingw/sources/[A-Za-z0-9_.+%-]+[.]src[.]tar[.]zst")
RECIPE_URL = re.compile(r"https://github[.]com/msys2/MINGW-packages/blob/[a-f0-9]{40}/[A-Za-z0-9_+./-]+/PKGBUILD")
MAX_PACKAGE_BYTES = 2 * 1024**3


def require(b, label):
    a.require(b, label)


def digest(s):
    require(isinstance(s, str) and HEX.fullmatch(s), "invalid-sha256")
    return s


def guard():
    require(sys.platform == "win32" and os.environ.get("GITHUB_ACTIONS") == "true"
            and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
            and os.environ.get("GITHUB_REPOSITORY") == "haaihond/nuvio-gpui"
            and os.environ.get("RUNNER_OS") == "Windows" and os.environ.get("RUNNER_ARCH") == "X64",
            "not-dedicated-authorized-windows-runner")
    return a.plain(Path(os.environ["RUNNER_TEMP"])), a.plain(Path(os.environ["GITHUB_WORKSPACE"]))


def default_mpv_absent():
    for name in ("libmpv-2.dll", "mpv-2.dll"):
        try:
            os.lstat(Path(r"C:\msys64\ucrt64\bin", name))
        except FileNotFoundError:
            continue
        raise a.AuditBlocked("default-msys2-libmpv-present-clean-host-required")


class IsolatedMsys(a.Msys):
    r"""Same read-only provenance checks, but on a separate authenticated install.

    The default C:\msys64 runtime is deliberately not used or modified.
    The future operator prepares a full official MSYS2 installation in the
    explicitly authorized private runner root before invoking this pipeline.
    """
    def __init__(self, base, scratch):
        self.base = a.plain(base)
        require(self.base.is_dir() and self.base.is_relative_to(scratch)
                and self.base != Path(r"C:\msys64"), "isolated-msys-root-required")
        self.bin = a.plain(self.base/"usr/bin")
        self.runtime = a.plain(self.base/"ucrt64/bin")
        self.cache = a.plain(self.base/"var/cache/pacman/pkg")
        root = os.environ.get("SystemRoot","")
        require(root.casefold() == r"c:\windows","unexpected-windows-root")
        self.env = {"PATH":str(self.bin)+r";C:\Windows\System32",
                    "SystemRoot":root,"WINDIR":root,"LANG":"C","LC_ALL":"C","MSYSTEM":"MSYS"}


def explicit_file(root, name, expected):
    require(isinstance(name, str) and SAFE_FILE.fullmatch(name) and not name.endswith("."),
            "invalid-explicit-file-basename")
    candidate = a.file(root / name)
    require(a.sha(candidate) == digest(expected), "reviewed-file-hash-mismatch")
    return candidate


def walk_runtime(exe, runtime_dir, validator, extras):
    # Include explicitly reviewed runtime-loaded DLL roots as well as static
    # executable/libmpv imports; every dependency gets the same audit.
    require(validator.pe_machine(exe, False) == 0x8664, "wrong-app-architecture")
    require(isinstance(extras, list) and len(extras) == len(set(extras)) and len(extras) <= 64,
            "bad-dynamic-roots")
    pending = {"libmpv-2.dll"}
    by_name = {}
    def add_names(names):
        for name in names:
            if validator.windows_inbox_import(name):
                continue
            require(validator.DLL_NAME.fullmatch(name) is not None, "unsafe-import")
            if name not in by_name:
                pending.add(name)
    for extra in extras:
        require(isinstance(extra, str) and validator.DLL_NAME.fullmatch(extra) is not None
                and not validator.windows_inbox_import(extra), "invalid-dynamic-root")
    add_names(extras)
    add_names(validator.pe_imports(exe))
    while pending:
        name = min(pending)
        pending.remove(name)
        if name in by_name:
            continue
        require(not validator.windows_inbox_import(name), "system-import-as-runtime")
        require(validator.DLL_NAME.fullmatch(name) is not None, "unsafe-runtime-basename")
        item = a.file(runtime_dir / name)
        require(item.parent == runtime_dir and validator.pe_machine(item, True) == 0x8664,
                "wrong-runtime-architecture")
        by_name[name] = item
        require(len(by_name) <= a.MAX_FILES, "closure-too-large")
        add_names(validator.pe_imports(item))
    require("mpv-2.dll" not in by_name, "ambiguous-libmpv")
    rows = sorted(by_name.items())
    validator.validate_windows_imports(exe, rows)
    return rows


def inventory(exe, validator, m, extras):
    rows, packages = [], {}
    for name, p in walk_runtime(exe, m.runtime, validator, extras):
        owner = m.owner(p)
        if owner not in packages:
            version, refs = m.package(owner)
            packages[owner] = {"version": version, "refs": refs, "archive": m.archive(owner, version)}
        q = packages[owner]
        member = a.identify_reference(q["refs"], m.posix(p))
        rows.append({"name": name, "package": owner, "version": q["version"],
                     "sha256": m.bytes_match(p, member, q["archive"])})
    evidence = []
    for owner, q in sorted(packages.items()):
        entries = []
        for member in a.notices(q["refs"], owner):
            item = m.base / member[1:]
            entries.append({"member": member, "sha256": m.bytes_match(item, member, q["archive"])})
        evidence.append({"package": owner, "version": q["version"],
                         "binary_archive_sha256": a.sha(q["archive"]), "notice_candidates": entries})
    require(sum((m.runtime / r["name"]).stat().st_size for r in rows) <= MAX_PACKAGE_BYTES,
            "runtime-size-cap-exceeded")
    return {"app_sha256": a.sha(exe), "files": rows, "packages": evidence, "dynamic_roots": extras}


def verified_compressed_pair(tools, fixture, compressed, expected=None):
    """Two separate encodes and complete decodes bind disposable test media, not shipped inputs."""
    if expected is not None:
        digest(expected)
    repeat = compressed.with_name("portable-fixture-repeat.mp4")
    first = codec.generate(tools, fixture, compressed)
    second = codec.generate(tools, fixture, repeat)
    observed = digest(first["sha256"])
    require(second["sha256"] == observed and first == second
            and a.sha(compressed) == observed and a.sha(repeat) == observed,
            "compressed-fixture-reproduction-mismatch")
    require(expected is None or observed == expected, "reviewed-compressed-fixture-digest-mismatch")
    require(a.sha(fixture) == FIXTURE_SHA256, "raw-fixture-changed-during-encoding")
    tools.check()
    repeat.unlink()
    return first, observed


def codec_review(approval):
    """Review is separate from shipped DLLs and sources; never infer tool provenance."""
    digest(approval["codec_fixture_sha256"])
    if "compressed_fixture_sha256" in approval:
        digest(approval["compressed_fixture_sha256"])
    review = approval["test_codec_tools"]
    require(all(review.get(k) is True for k in (
        "approved", "test_only_not_redistributed", "native_dependency_closure_reviewed",
        "runtime_loaded_components_reviewed", "isolated_prefix_reviewed")),
        "test-codec-tool-review-incomplete")
    archives = review["source_archives"]
    require(isinstance(archives,list) and 1 <= len(archives) <= 64,
            "test-codec-archives-unreviewed")
    known = set()
    for item in archives:
        h = digest(item["sha256"])
        require(h not in known and SAFE_FILE.fullmatch(item["file"]) is not None
                and re.fullmatch(r"https://[A-Za-z0-9.-]+/[A-Za-z0-9_+./%~=-]+",item["url"]) is not None
                and "/../" not in item["url"]
                and item.get("official_versioned_origin_reviewed") is True
                and item.get("authenticated_origin_reviewed") is True,
                "test-codec-archive-provenance-unreviewed")
        known.add(h)
    files = review["files"]
    require(isinstance(files,list) and 2 <= len(files) <= a.MAX_FILES,
            "test-codec-files-unreviewed")
    names = {}
    seen_archives=set()
    for item in files:
        name=item["name"]
        require(isinstance(name,str) and re.fullmatch(r"[a-z0-9][a-z0-9._+-]{0,122}[.](?:exe|dll)",name)
                and (name in {"ffmpeg.exe","ffprobe.exe"} or name.endswith(".dll"))
                and name not in names and item.get("matches_authenticated_archive_reviewed") is True
                and item["source_archive_sha256"] in known,
                "test-codec-file-unverified")
        names[name]=digest(item["sha256"])
        seen_archives.add(item["source_archive_sha256"])
    require({"ffmpeg.exe","ffprobe.exe"} <= names.keys() and seen_archives==known,
            "test-codec-tool-or-provenance-coverage-incomplete")
    roots=review["dynamic_roots"]
    require(isinstance(roots,list) and len(roots)<=64 and len(roots)==len(set(roots))
            and all(isinstance(n,str) and n.endswith(".dll") and n in names for n in roots),
            "test-codec-dynamic-roots-invalid")
    return names


def codec_dependency_check(prefix,names,validator,roots):
    """Exact separate executable+normal/delay/dynamic DLL closure, no PATH lookup."""
    entries=list(prefix.iterdir())
    lower=[p.name.lower() for p in entries]
    require(len(lower)==len(set(lower)) and set(lower)==set(names),
            "test-codec-prefix-layout-mismatch")
    for item in entries:
        require(a.file(item).parent==prefix and a.sha(item)==names[item.name.lower()],
                "test-codec-prefix-byte-mismatch")
    dll_names={n for n in names if n.endswith(".dll")}
    pending=set(roots)
    visited=set()
    def add(image):
        for name in validator.pe_imports(image):
            if validator.windows_inbox_import(name): continue
            require(validator.DLL_NAME.fullmatch(name) is not None and name in dll_names,
                    "test-codec-missing-import")
            if name not in visited:pending.add(name)
    for name in ("ffmpeg.exe","ffprobe.exe"):
        image=prefix/name
        require(validator.pe_machine(image,False)==0x8664,"test-codec-executable-not-x64")
        add(image)
    require(all(n in dll_names for n in roots),"test-codec-dynamic-root-not-provided")
    while pending:
        name=min(pending);pending.remove(name)
        if name in visited:continue
        require(name in dll_names and not validator.windows_inbox_import(name)
                and validator.pe_machine(prefix/name,True)==0x8664,
                "test-codec-dll-invalid")
        visited.add(name)
        add(prefix/name)
    require(visited==dll_names,"test-codec-unreferenced-dll")
    runtime=[(n,prefix/n) for n in sorted(dll_names)]
    for name in ("ffmpeg.exe","ffprobe.exe"):
        validator.validate_windows_imports(prefix/name,runtime)


def verified_codec_tools(approval,prefix,provenance,msys_root,source_root,scratch,validator):
    prefix=a.plain(prefix);provenance=a.plain(provenance)
    require(prefix.is_dir() and provenance.is_dir() and prefix.is_relative_to(scratch)
            and provenance.is_relative_to(scratch) and prefix!=scratch and provenance!=scratch
            and not prefix.is_relative_to(msys_root) and not msys_root.is_relative_to(prefix)
            and not provenance.is_relative_to(source_root) and not source_root.is_relative_to(provenance)
            and not prefix.is_relative_to(source_root) and not source_root.is_relative_to(prefix)
            and not provenance.is_relative_to(msys_root) and not msys_root.is_relative_to(provenance)
            and not prefix.is_relative_to(provenance) and not provenance.is_relative_to(prefix),
            "test-codec-prefix-or-provenance-not-separate")
    names=codec_review(approval)
    for item in approval["test_codec_tools"]["source_archives"]:
        explicit_file(provenance,item["file"],item["sha256"])
    codec_dependency_check(prefix,names,validator,approval["test_codec_tools"]["dynamic_roots"])
    return codec.Tools(prefix,names["ffmpeg.exe"],names["ffprobe.exe"],reviewed_files=names)


def review_approval(approval, observed):
    common_review(approval, observed)
    require("provider_review_sha256" not in approval and "static_provider_sha256" not in approval
            and "source_built_provider_sha256" not in approval,
            "static-review-not-valid-for-msys")
    sources = approval["package_sources"]
    require(isinstance(sources, list), "missing-package-source-list")
    expected = {(p["package"], p["version"], p["binary_archive_sha256"]) for p in observed["packages"]}
    found = {(p["package"], p["version"], p["binary_archive_sha256"]) for p in sources}
    require(len(sources) == len(expected) and found == expected, "source-package-version-coverage")
    for p in sources:
        require(SOURCE_URL.fullmatch(p["source_url"]) is not None
                and RECIPE_URL.fullmatch(p["recipe_url"]) is not None
                and "/../" not in p["recipe_url"]
                and p.get("source_matches_binary_reviewed") is True
                and p.get("license_and_build_flags_reviewed") is True,
                "reviewed-official-source-or-recipe-incomplete")
        digest(p["source_sha256"]); digest(p["recipe_sha256"])
        require(p.get("source_components_complete_reviewed") is True
                and isinstance(p.get("supplemental_sources"), list)
                and len(p["supplemental_sources"]) <= 64,
                "complete-corresponding-source-components-unreviewed")
        for extra in p["supplemental_sources"]:
            require(extra.get("official_versioned_origin_reviewed") is True
                    and re.fullmatch(r"https://[A-Za-z0-9.-]+/[A-Za-z0-9_+./%~=-]+",
                                     extra["url"]) is not None
                    and "/../" not in extra["url"], "supplemental-source-origin-unreviewed")
            digest(extra["sha256"])

    return sources



def common_review(approval, observed):
    review = approval["review"]
    require(review.get("approved") is True and isinstance(review.get("reviewer"), str)
            and 0 < len(review["reviewer"]) <= 200
            and review.get("scope") == "private-development-recipients"
            and all(review.get(k) is True for k in (
                "corresponding_source_complete", "notices_complete", "native_dependency_closure_reviewed",
                "runtime_loaded_components_reviewed", "redistribution_terms_reviewed"))
            and review.get("non_dll_runtime_required") is False,
            "human-review-incomplete")
    require(approval.get("inventory") == observed, "observed-closure-or-version-drift")
    require(re.fullmatch(r"[a-f0-9]{40}", approval["project_source"]["git_commit"]) is not None,
            "project-source-revision-unpinned")
    require(approval["project_source"]["matches_executable_reviewed"] is True,
            "project-correspondence-unreviewed")
    digest(approval["project_source"]["sha256"]); digest(approval["notices"]["sha256"])
    digest(approval["project_license_sha256"])
    digest(approval["probe_sha256"]); digest(approval["fixture_sha256"])
    require(approval["fixture_sha256"] == FIXTURE_SHA256, "generated-avi-hash-not-pinned")
    digest(approval["prepare_runtime_sha256"]); digest(approval["console_inspector_sha256"])
    mode=approval.get("compressed_fixture_mode","windows-tools")
    require(mode in {"windows-tools",stored.MODE},"unknown-compressed-fixture-review-mode")
    if mode=="windows-tools":
        require("stored_fixture" not in approval,"stored-review-not-valid-for-windows-tools")
        codec_review(approval)
    else:
        require("stored_fixture" in approval and "test_codec_tools" not in approval,"stored-fixture-review-mode-mismatch")
        digest(approval["compressed_fixture_sha256"])

def copy_exact(source, target, digest_value):
    require(a.sha(source) == digest_value and not target.exists(), "bad-copy-preimage-or-target")
    with source.open("rb") as src, target.open("xb") as dst:
        shutil.copyfileobj(src, dst)
    require(a.sha(source) == digest_value and a.sha(target) == digest_value, "copied-byte-mismatch")


def zip_exact(path, files):
    names = [name for name,_,_ in files]
    require(len(names) == len(set(n.casefold() for n in names)), "duplicate-zip-path")
    for name, item, expected in files:
        require(not PurePosixPath(name).is_absolute() and ".." not in PurePosixPath(name).parts
                and a.sha(item) == expected, "unsafe-or-changed-zip-input")
    with zipfile.ZipFile(path, "x", compression=zipfile.ZIP_DEFLATED, allowZip64=True) as z:
        for name,item,_ in files:
            z.write(item, name)
    with zipfile.ZipFile(path) as z:
        require(sorted(z.namelist()) == sorted(names) and z.testzip() is None, "zip-readback-failed")
        for name,item,expected in files:
            with z.open(name) as f:
                require(hashlib.file_digest(f, "sha256").hexdigest() == expected and a.sha(item) == expected,
                        "zip-entry-byte-mismatch")


def stage_common_roots(roots,stage):
    require(stage.is_dir() and not list(stage.iterdir()),"common-runtime-stage-not-empty")
    for row in roots:copy_exact(row.path,stage/row.name,row.sha256)
    return [{"name":row.name,"sha256":row.sha256} for row in roots]


def verified_stored_inputs(approval,workspace):
    helper=a.file(Path(pack.__file__))
    require(helper==workspace/"tools/windows-portable/portable_fixture_pack.py"
            and a.sha(helper)==digest(approval["stored_fixture"]["pack_sha256"]),"stored-fixture-pack-helper-unreviewed")
    actual=stored.review_inputs(approval,workspace)
    require(actual==pack.canonical_inputs(),"stored-fixture-review-does-not-match-canonical-pins")
    return actual


def native_powershell():
    return a.file(Path(r"C:\Program Files\PowerShell\7\pwsh.exe"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    providers=parser.add_mutually_exclusive_group(required=True)
    providers.add_argument("--isolated-msys-root", type=Path)
    providers.add_argument("--static-release-archive", type=Path)
    providers.add_argument("--source-built-root", type=Path)
    parser.add_argument("--provider-review", type=Path)
    parser.add_argument("--provider-review-sha256")
    parser.add_argument("--binary-sha256", required=True)
    parser.add_argument("--package-script", type=Path, required=True)
    parser.add_argument("--package-script-sha256", required=True)
    parser.add_argument("--probe", type=Path)
    parser.add_argument("--console-inspector", type=Path)
    parser.add_argument("--review", type=Path)
    parser.add_argument("--review-sha256")
    parser.add_argument("--source-dir", type=Path)
    parser.add_argument("--codec-tool-prefix", type=Path)
    parser.add_argument("--codec-provenance-dir", type=Path)
    parser.add_argument("--dynamic-root", action="append", default=[])
    parser.add_argument("--output", type=Path)
    parser.add_argument("--scope", choices=("core-only", "engine-complete"))
    parser.add_argument("--compressed-fixture-mode", choices=("windows-tools",stored.MODE),default="windows-tools")
    parser.add_argument("--sidecar-stage", type=Path)
    parser.add_argument("--sidecar-manifest-sha256")
    parser.add_argument("--sidecar-review", type=Path)
    parser.add_argument("--sidecar-review-sha256")
    parser.add_argument("--sidecar-source-root", type=Path)
    args = parser.parse_args()
    with ExitStack() as stack:
        return run_pipeline(args,stack)


@dataclass(frozen=True)
class Provider:
    inventory: dict
    runtime_dir: Path
    source_entries: tuple
    public_manifest: dict
    reserved_root: Path
    recheck: object
    static_only: bool = False


def disjoint(a_path,b_path):
    return not a_path.is_relative_to(b_path) and not b_path.is_relative_to(a_path)


def run_pipeline(args,stack):
    scratch, workspace = guard()
    default_mpv_absent()
    binary = a.file(args.binary)
    require(binary.name == "nuvio-gpui.exe" and (binary.is_relative_to(scratch) or binary.is_relative_to(workspace))
            and a.sha(binary) == digest(args.binary_sha256), "wrong-future-runner-binary")
    pkgscript = a.file(args.package_script)
    require(pkgscript == workspace/"apps/desktop-gpui/tools/package-native/package.py",
            "unexpected-package-script-path")
    validator = a.load_validator(pkgscript, digest(args.package_script_sha256))
    is_static=args.static_release_archive is not None
    is_built=getattr(args,"source_built_root",None) is not None
    if is_built:
        require(os.environ.get("GITHUB_EVENT_NAME")=="workflow_dispatch" and os.environ.get("GITHUB_REF")=="refs/heads/main",
                "source-built-manual-main-only")
    if is_built or is_static:
        require(args.review is not None and args.provider_review is not None and args.provider_review_sha256 is not None
                and not args.dynamic_root,"static-provider-requires-two-reviews-no-dynamic-roots")
    else:
        require(args.provider_review is None and args.provider_review_sha256 is None,"unexpected-static-provider-review")
        m = IsolatedMsys(args.isolated_msys_root,scratch)
        result = inventory(binary, validator, m, sorted(args.dynamic_root))
    sc_inputs=tuple(getattr(args,name,None) for name in ("sidecar_stage","sidecar_manifest_sha256","sidecar_review","sidecar_review_sha256","sidecar_source_root"))
    if args.review is None:
        require(all(v is None for v in sc_inputs),"diagnostic-mode-cannot-stage-sidecars")
        require(all(v is None for v in (args.output, args.review_sha256, args.source_dir, args.probe, args.console_inspector, args.codec_tool_prefix, args.codec_provenance_dir)),
                "inventory-only-mode-cannot-build")
        require(args.scope is None,"diagnostic-mode-cannot-claim-package-scope")
        print(json.dumps({"scope": "diagnostic-only, no redistribution approval", "inventory": result,
                          "zip_created": False}, sort_keys=True))
        return 0
    require(args.scope in {"core-only","engine-complete"},"explicit-package-scope-required")
    wants_engines=args.scope=="engine-complete"
    require(all(v is not None for v in sc_inputs) if wants_engines else all(v is None for v in sc_inputs),
            "scope-and-sidecar-inputs-mismatch")
    fixture_mode=getattr(args,"compressed_fixture_mode","windows-tools")
    stored_mode=fixture_mode==stored.MODE
    require(fixture_mode in {"windows-tools",stored.MODE} and
            (all(v is None for v in (args.codec_tool_prefix,args.codec_provenance_dir)) if stored_mode
             else all(v is not None for v in (args.codec_tool_prefix,args.codec_provenance_dir))),"compressed-fixture-mode-tool-input-mismatch")
    require(all(v is not None for v in (args.output, args.review_sha256, args.source_dir, args.probe, args.console_inspector)),
            "incomplete-reviewed-build-inputs")
    rev = a.file(args.review)
    require((rev.is_relative_to(scratch) or rev.is_relative_to(workspace)) and
            a.sha(rev) == digest(args.review_sha256), "review-digest-mismatch")
    approval = static.read_json(rev)
    require(approval.get("package_scope")==args.scope,"review-package-scope-mismatch")
    require(approval.get("compressed_fixture_mode","windows-tools")==fixture_mode,"review-compressed-fixture-mode-mismatch")
    srcroot = a.plain(args.source_dir)
    require(srcroot.is_dir() and srcroot.is_relative_to(scratch), "source-root-must-be-runner-private")
    require(approval["project_source"]["git_commit"] == os.environ.get("GITHUB_SHA"),
            "project-source-revision-does-not-match-runner-checkout")
    if is_static:
        archive=a.file(args.static_release_archive);provider_review=a.file(args.provider_review)
        root=archive.parent
        require(root.is_relative_to(scratch) and root!=scratch and provider_review.parent==root
                and disjoint(root,srcroot) and disjoint(root,workspace) and disjoint(root,binary)
                and disjoint(root,rev) and srcroot!=scratch,
                "static-provider-input-prefix-not-separate")
        require(a.sha(provider_review)==digest(args.provider_review_sha256)
                and approval.get("provider_review_sha256")==args.provider_review_sha256
                and approval.get("provider")==static.PROVIDER and "package_sources" not in approval,
                "static-provider-common-review-binding-mismatch")
        static_helper=a.file(Path(static.__file__))
        require(static_helper==workspace/"tools/windows-portable/static_provider.py"
                and a.sha(static_helper)==digest(approval["static_provider_sha256"]),"static-provider-helper-unreviewed")
        stage=Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="static-provider-",dir=scratch)))
        prepared=static.prepare(binary,archive,provider_review,args.provider_review_sha256,srcroot,stage,
                                validator,approval["project_source"]["git_commit"])
        common_review(approval,prepared.inventory)
        def recheck_static():
            require(a.sha(static_helper)==approval["static_provider_sha256"],"static-provider-helper-drift")
            prepared.recheck()
        provider=Provider(prepared.inventory,prepared.runtime.parent,prepared.source_entries,
                         {"static_provider":prepared.public_provider_manifest,
                          "provider_review_sha256":args.provider_review_sha256,
                          "static_provider_sha256":approval["static_provider_sha256"]},root,recheck_static,True)
    elif is_built:
        root=a.plain(args.source_built_root);provider_review=a.file(args.provider_review)
        require(root.is_dir() and root.is_relative_to(scratch) and root!=scratch and
                srcroot!=scratch and provider_review.parent==root and disjoint(srcroot,workspace) and
                disjoint(srcroot,binary) and disjoint(srcroot,rev) and
                all(disjoint(root,item) for item in (srcroot,workspace,binary,rev)),
                "source-built-input-prefix-not-separate")
        require(a.sha(provider_review)==digest(args.provider_review_sha256)
                and approval.get("provider_review_sha256")==args.provider_review_sha256
                and approval.get("provider")==built.PROVIDER and "package_sources" not in approval
                and "static_provider_sha256" not in approval,
                "source-built-common-review-binding-mismatch")
        built_helper=a.file(Path(built.__file__))
        require(built_helper==workspace/"tools/windows-portable/source_built_provider.py"
                and a.sha(built_helper)==digest(approval["source_built_provider_sha256"]),
                "source-built-helper-unreviewed")
        prepared=built.prepare(binary,root,provider_review,args.provider_review_sha256,srcroot,
                               validator,approval["project_source"]["git_commit"])
        common_review(approval,prepared.inventory)
        def recheck_built():
            require(a.sha(built_helper)==approval["source_built_provider_sha256"],"source-built-helper-drift")
            prepared.recheck()
        provider=Provider(prepared.inventory,prepared.runtime_dir,prepared.source_entries,
                          {"source_built_provider":prepared.public_provider_manifest,
                           "provider_review_sha256":args.provider_review_sha256,
                           "source_built_provider_sha256":approval["source_built_provider_sha256"]},
                          root,recheck_built)
    else:
        sources = review_approval(approval, result)
        sources_zip = []
        for package in sources:
            source = explicit_file(srcroot, package["source_file"], package["source_sha256"])
            recipe = explicit_file(srcroot, package["recipe_file"], package["recipe_sha256"])
            group = package["package"]
            require(a.NAME.fullmatch(group) is not None, "unexpected-source-package-name")
            sources_zip.extend([(f"packages/{group}/{source.name}",source,package["source_sha256"]),
                                (f"packages/{group}/{recipe.name}",recipe,package["recipe_sha256"])])
            for extra in package["supplemental_sources"]:
                item = explicit_file(srcroot, extra["file"], extra["sha256"])
                sources_zip.append((f"packages/{group}/supplemental/{item.name}",item,extra["sha256"]))
        def recheck_msys():
            require(inventory(binary,validator,m,sorted(args.dynamic_root))==result,"msys-provider-drift")
        public_sources=[{k:p[k] for k in ("package","version","binary_archive_sha256",
            "source_url","source_file","source_sha256","recipe_url","recipe_file","recipe_sha256")}
            | {"supplemental_sources":[{k:e[k] for k in ("url","file","sha256")} for e in p["supplemental_sources"]]}
            for p in sources]
        provider=Provider(result,m.runtime,tuple(sources_zip),{"package_sources":public_sources},m.base,recheck_msys)
    result=provider.inventory
    require(not any(row["name"].casefold() in {"nuvio_engine.dll","nuvio-usenet.exe"} for row in result["files"]),
            "sidecars-cannot-enter-untyped-provider-inventory")
    sources_zip=list(provider.source_entries)
    staged=None
    if wants_engines:
        scstage=a.plain(args.sidecar_stage);scsrc=a.plain(args.sidecar_source_root);screview=a.file(args.sidecar_review)
        require(all(root.is_relative_to(scratch) and root!=scratch and disjoint(root,workspace)
                    and disjoint(root,srcroot) and disjoint(root,provider.reserved_root)
                    and (stored_mode or (disjoint(root,a.plain(args.codec_tool_prefix)) and disjoint(root,a.plain(args.codec_provenance_dir))))
                    for root in (scstage,scsrc)) and screview.is_relative_to(scratch)
                and disjoint(screview,srcroot) and disjoint(screview,scstage) and disjoint(screview,provider.reserved_root),"sidecar-inputs-not-isolated")
        require(approval.get("sidecar_review_sha256")==digest(args.sidecar_review_sha256)
                and approval.get("sidecar_manifest_sha256")==digest(args.sidecar_manifest_sha256),"common-sidecar-review-binding-mismatch")
        helper_root=workspace/"tools/windows-portable"
        contract=a.file(Path(sidecars.__file__));preparer=a.file(Path(sidecars.sc.__file__));pins=a.file(helper_root/"sidecars/usenet-notice-pins.json")
        require(contract==helper_root/"sidecar_contract.py" and preparer==helper_root/"sidecars/prepare.py"
                and all(a.sha(path)==digest(approval[key]) for path,key in ((contract,"sidecar_contract_sha256"),
                        (preparer,"sidecar_prepare_sha256"),(pins,"sidecar_notice_pins_sha256"))),"sidecar-helpers-unreviewed")
        staged=sidecars.inspect(scstage,args.sidecar_manifest_sha256,scsrc,screview,args.sidecar_review_sha256,
                                result["app_sha256"],approval["project_source"]["git_commit"],validator,pins)
        sources_zip.extend(staged.source_entries);sources_zip.extend(staged.notice_entries)
    roots=sidecars.common_roots(binary,provider,validator,staged)

    project = approval["project_source"]
    source = explicit_file(srcroot,project["file"],project["sha256"])
    sources_zip.append((f"project/{source.name}",source,project["sha256"]))
    notices = explicit_file(srcroot,approval["notices"]["file"],approval["notices"]["sha256"])
    if is_static or is_built:
        require(notices!=source and not ({source,notices}&set(prepared.private_evidence_paths))
                and not ({source,notices}&{item for _,item,_ in provider.source_entries})
                and all(item.suffix.lower() not in {".dll",".exe",".jar",".a",".lib"}
                        and item.name.casefold() not in {PurePosixPath(n).name.casefold() for n in static.SDK|static.BDJ_JARS}
                        and item.name!=static.RELEASE.name for item in (source,notices)),
                "private-provider-evidence-or-binary-not-common-source")
    project_license = a.file(workspace/"LICENSE")
    require(a.sha(project_license) == approval["project_license_sha256"], "project-license-mismatch")

    probe = a.file(args.probe)
    require(probe == workspace/"tools/windows-portable/verify-portable-windows.ps1"
            and a.sha(probe) == approval["probe_sha256"], "unexpected-clean-probe-script")
    inspector = a.file(args.console_inspector)
    require(inspector.is_relative_to(scratch) and inspector.name == "no-console.exe"
            and a.sha(inspector) == approval["console_inspector_sha256"]
            and validator.pe_machine(inspector, False) == 0x8664, "wrong-console-inspector")
    helper = a.file(Path(replay.__file__))
    require(helper == workspace/"tools/windows-portable/prepare_runtime.py"
            and a.sha(helper) == approval["prepare_runtime_sha256"], "unreviewed-zip-replay-helper")
    codec_helper=a.file(Path(codec.__file__))
    require(codec_helper==workspace/"tools/windows-portable/codec_fixture.py"
            and a.sha(codec_helper)==approval["codec_fixture_sha256"],
            "unreviewed-compressed-fixture-generator")
    if stored_mode:
        verified_stored_inputs(approval,workspace)
        tools=None
    else:
        tools=verified_codec_tools(approval,args.codec_tool_prefix,args.codec_provenance_dir,
                                   provider.reserved_root,srcroot,scratch,validator)
    if wants_engines:
        # Exercise the actual common private staging interface, but never start
        # app/engines or build a distributable until a reviewed native transport/
        # protocol probe is implemented and independently validated in isolation.
        with tempfile.TemporaryDirectory(prefix="engine-complete-private-stage-",dir=scratch) as tmp:
            stage=Path(tmp);stage_common_roots(roots,stage)
            staged.recheck();provider.recheck()
            require(False,"engine-complete-native-sidecar-gate-not-established")
    dest = args.output
    require(dest.is_absolute() and dest.name == "nuvio-portable-core-only-reviewed" and
            a.plain(dest.parent).is_relative_to(scratch) and not dest.exists(), "unexpected-output-path")
    # Keep executable and dependent DLLs in a new disposable private directory.
    # No final artifact directory exists unless exact ZIP replay and all checks succeed.
    with tempfile.TemporaryDirectory(prefix="portable-stage-", dir=scratch) as name:
        work = Path(name)
        # Verify both synthetic inputs before even creating candidate ZIPs or staging app payload.
        if stored_mode:
            fixture,raw_sha,compressed,compressed_sha=pack.verified_fixture_pair(work)
            media_evidence=verified_stored_inputs(approval,workspace)[2]
            require(raw_sha==FIXTURE_SHA256 and compressed_sha==approval["compressed_fixture_sha256"],
                    "stored-fixture-pair-not-reviewed")
        else:
            fixture=work/"portable-fixture.avi"
            replay.generate(fixture)
            compressed=work/"portable-fixture.mp4"
            media_evidence, compressed_sha = verified_compressed_pair(
                tools, fixture, compressed, approval.get("compressed_fixture_sha256"))
        require(a.sha(fixture)==FIXTURE_SHA256==approval["fixture_sha256"],
                "deterministic-moving-avi-digest-mismatch")
        stage = work/"application"; stage.mkdir()
        app_files=stage_common_roots(roots,stage)
        copy_exact(notices, stage/"RuntimeNotices.txt", approval["notices"]["sha256"])
        manifest = stage/"runtime-files.json"
        manifest.write_text(json.dumps({"files":app_files},sort_keys=True)+"\n",encoding="utf-8")
        manifest_sha = a.sha(manifest)
        output = work/"result"; output.mkdir()
        app_zip = [(row["name"],stage/row["name"],row["sha256"]) for row in app_files]
        # Ship the exact package/source/recipe mapping without human names,
        # private local paths, archive bytes or runtime process information.
        public_manifest = work/"SOURCE-AND-RUNTIME-MANIFEST.json"
        public_manifest.write_text(json.dumps({
            "inventory": result,
            "package_scope":"core-only",
            "engine_readiness":{"torrent":"not-included-not-native-verified","usenet":"not-included-not-native-verified"},
            "scope_notice":"Local and supported HTTP(S) playback development package only. Torrent and Usenet engines are not included. Not full engine parity or a complete self-contained app release.",
            **provider.public_manifest,
            "project_source": {k:project[k] for k in ("git_commit","file","sha256")},
            "project_license_sha256":approval["project_license_sha256"],
            "runtime_notices_sha256":approval["notices"]["sha256"],
            "review_manifest_sha256":args.review_sha256,
            "probe_sha256":approval["probe_sha256"],
            "prepare_runtime_sha256":approval["prepare_runtime_sha256"],
            "console_inspector_sha256":approval["console_inspector_sha256"],
            "synthetic_raw_avi_sha256":approval["fixture_sha256"],
            "synthetic_compressed_mp4_sha256":compressed_sha,
            "compressed_fixture_independent_encodes":2,
            "compressed_fixture_mode":fixture_mode,
            "compressed_fixture_encode_platform":"reviewed Linux" if stored_mode else "native Windows runner",
            "compressed_fixture_windows_rehydrations":2 if stored_mode else 0,
            "stored_fixture_receipt_sha256":approval["stored_fixture"]["receipt_sha256"] if stored_mode else None,
            "stored_fixture_recipe_sha256":approval["stored_fixture"]["recipe_sha256"] if stored_mode else None,
            "stored_fixture_pack_sha256":approval["stored_fixture"]["pack_sha256"] if stored_mode else None,
            "compressed_fixture_prior_digest_pin":approval.get("compressed_fixture_sha256"),
            "codec_fixture_sha256":approval["codec_fixture_sha256"],
            "compressed_fixture_codec_evidence": {k:media_evidence[k] for k in (
                "container","duration_seconds","video","audio","decoded_frames","decoded_stereo_pcm")},
            "verification_scope":"native local-profile startup plus raw AVI and H.264/AAC synthetic playback on clean-path Windows runner",
            "source_companion":"NuvioGPUI-CorrespondingSource-core-only.zip"
        },indent=2,sort_keys=True)+"\n",encoding="utf-8")
        evidence_files= [("LICENSE.txt",project_license,approval["project_license_sha256"]),
                         ("SOURCE-AND-RUNTIME-MANIFEST.json",public_manifest,a.sha(public_manifest))]
        app_zip += [*evidence_files,("RuntimeNotices.txt",stage/"RuntimeNotices.txt",approval["notices"]["sha256"]),
                    ("runtime-files.json",manifest,manifest_sha)]
        source_zip = [*sources_zip,*evidence_files,("RuntimeNotices.txt",notices,approval["notices"]["sha256"])]
        zip_exact(output/"NuvioGPUI-Windows-x64-core-only.zip", app_zip)
        zip_exact(output/"NuvioGPUI-CorrespondingSource-core-only.zip",source_zip)
        sums = output/"SHA256SUMS"
        def zip_sha(path):
            path = a.plain(path)
            require(path.is_file() and 0 < path.stat().st_size <= 8 * 1024**3, "zip-output-size-cap")
            with path.open("rb") as f: return hashlib.file_digest(f,"sha256").hexdigest()
        # Exact built ZIPs remain inside a private temporary directory: no
        # upload/move yet. Replay the application ZIP, not the pre-ZIP stage.
        app_archive = output/"NuvioGPUI-Windows-x64-core-only.zip"
        source_archive = output/"NuvioGPUI-CorrespondingSource-core-only.zip"
        app_archive_sha, source_archive_sha = zip_sha(app_archive), zip_sha(source_archive)
        extracted = work/"replayed-archive"
        expected = {name:expected_sha for name,_,expected_sha in app_zip}
        require(replay.prepare(app_archive, app_archive_sha, extracted, expected) == expected,
                "replayed-archive-entry-hash-mismatch")
        exe = extracted/"nuvio-gpui.exe"
        require(validator.pe_machine(exe, False) == 0x8664, "extracted-executable-not-x64")
        extracted_runtime = []
        for row in result["files"]:
            dll = extracted/row["name"]
            require(validator.pe_machine(dll,True) == 0x8664, "extracted-dll-not-x64")
            extracted_runtime.append((row["name"],dll))
        validator.validate_windows_imports(exe, sorted(extracted_runtime))
        if provider.static_only:static.static_imports(exe,extracted/"libmpv-2.dll",validator)
        require(a.sha(fixture)==approval["fixture_sha256"] and a.sha(compressed)==compressed_sha,
                "verified-synthetic-media-changed-before-replay")
        default_mpv_absent()
        pwsh = native_powershell()
        run = subprocess.run([str(pwsh),"-NoLogo","-NoProfile","-NonInteractive","-File",str(probe),
                              "-Executable",str(exe),"-ExpectedSha256",result["app_sha256"],
                              "-Media",str(fixture),"-MediaSha256",approval["fixture_sha256"],
                              "-CompressedMedia",str(compressed),"-CompressedMediaSha256",compressed_sha,
                              "-RuntimeManifest",str(extracted/"runtime-files.json"),
                              "-RuntimeManifestSha256",manifest_sha,
                              "-NoConsoleInspector",str(inspector),
                              "-InspectorExpectedSha256",approval["console_inspector_sha256"]],
                              timeout=300,check=False)
        require(run.returncode == 0, "exact-portable-zip-clean-replay-failed")
        default_mpv_absent()
        require(a.sha(rev) == args.review_sha256 and a.sha(probe) == approval["probe_sha256"]
                and a.sha(helper) == approval["prepare_runtime_sha256"]
                and a.sha(fixture) == approval["fixture_sha256"]
                and a.sha(compressed) == compressed_sha
                and a.sha(codec_helper) == approval["codec_fixture_sha256"]
                and a.sha(inspector) == approval["console_inspector_sha256"],
                "review-or-probe-input-changed")
        # Recheck the distinct test-only tool prefix and provenance after actual replay.
        if stored_mode:
            require(verified_stored_inputs(approval,workspace)[2]==media_evidence,"stored-fixture-evidence-changed-after-replay")
        else:
            verified_codec_tools(approval,args.codec_tool_prefix,args.codec_provenance_dir,
                                 provider.reserved_root,srcroot,scratch,validator)
        provider.recheck()
        require(all(a.sha(item)==expected_sha for _,item,expected_sha in source_zip),
                "source-input-changed-during-replay")
        require(set(p.name for p in extracted.iterdir()) == set(expected)
                and all(a.sha(extracted/name) == value for name,value in expected.items()),
                "tested-extracted-files-changed")
        require(zip_sha(app_archive) == app_archive_sha and zip_sha(source_archive) == source_archive_sha,
                "candidate-zip-changed-during-replay")
        sums.write_text(f"{app_archive_sha}  {app_archive.name}\n{source_archive_sha}  {source_archive.name}\n",
                        encoding="utf-8")
        require(not dest.exists(), "destination-created-during-review")
        output.rename(dest)
    print(json.dumps({"scope":"core-only, torrent/Usenet engines not included; not an engine-complete release",
                      "zip_created":True,"test_scope":"exact extracted ZIP, isolated native console-free no-arg, changing raw AVI and H.264/AAC MP4 video, adjacent mpv; no audible-output claim",
                      "redistribution": "restricted to the reviewed scope; transfer not performed"}))
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError,ValueError,TypeError,KeyError,AttributeError,subprocess.SubprocessError) as exc:
        # Never output arbitrary paths/credentials/error texts in diagnostic mode.
        # Only our own fixed, single-token refusal reasons, never external diagnostics.
        code = str(exc) if isinstance(exc, a.AuditBlocked) and re.fullmatch(r"[a-z][a-z0-9-]{0,95}", str(exc)) else "input-or-runtime-error"
        print(json.dumps({"zip_created":False,"diagnostic_only":True,"error_type":type(exc).__name__,"code":code}))
        sys.exit(1)
