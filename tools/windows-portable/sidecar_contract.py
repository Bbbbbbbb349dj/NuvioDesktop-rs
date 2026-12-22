"""Private staging contract only. Never opens a network client or grants native readiness."""
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
import json
import re
import os
import audit as a
import static_provider as static
from sidecars import prepare as sc

@dataclass(frozen=True)
class Root:
    name: str
    path: Path
    kind: str
    sha256: str

@dataclass(frozen=True)
class StagedSidecars:
    roots: tuple
    source_entries: tuple
    notice_entries: tuple
    public_manifest: dict
    nonshippable_evidence: tuple
    recheck: object

ROOTS=(("nuvio_engine.dll","dll"),("nuvio-usenet.exe","exe"))
EVIDENCE={"p2p-origin-and-build","usenet-origin-and-build","complete-source-rights-review",
          "constrained-native-transport-probe-design"}

def req(c,label):a.require(c,label)

def exact(root,name,digest):
    req(static.verify_path(name)==name,"sidecar-unsafe-file-path")
    file=a.file(root.joinpath(*PurePosixPath(name).parts))
    req(a.sha(file)==static.digest(digest),"sidecar-input-digest-mismatch")
    return file

def inspect(stage,manifest_sha,source_root,review_path,review_sha,app_sha,project_commit,validator,pins_path):
    """Verify exact original preparation output + independent source/notice review inputs.

    Return typed roots for the common private staging interface. The prepared
    manifest's explicit native_tested=false and redistribution_ready=false are
    required, not rewritten. Actual isolated native transport gate is separate.
    """
    stage=a.plain(stage);source_root=a.plain(source_root);review_path=a.file(review_path);pins_path=a.file(pins_path)
    req(stage.is_dir() and source_root.is_dir() and not stage.is_relative_to(source_root)
        and not source_root.is_relative_to(stage) and not review_path.is_relative_to(stage),"sidecar-input-roots-not-separated")
    manifest_path=exact(stage,"sidecars-manifest.json",manifest_sha)
    req(a.sha(review_path)==static.digest(review_sha),"sidecar-review-pin-mismatch")
    review=static.read_json(review_path);manifest=static.read_json(manifest_path)
    req(review.get("schema")==1 and review.get("scope")=="engine-complete-development-candidate"
        and review.get("project_commit")==project_commit and isinstance(project_commit,str) and static.COMMIT.fullmatch(project_commit)
        and review.get("app_sha256")==static.digest(app_sha) and review.get("manifest_sha256")==manifest_sha
        and review.get("engine_archive_sha256")==sc.ENGINE_ARCHIVE_SHA and review.get("usenet_sha256")==sc.USENET_SHA
        and review.get("notice_pins_sha256")==a.sha(pins_path),"sidecar-review-binding-mismatch")
    flags=review["review"]
    req(flags.get("approved") is True and isinstance(flags.get("reviewer"),str) and 0<len(flags["reviewer"])<=200
        and all(flags.get(k) is True for k in ("exact_binary_origin_reviewed","complete_corresponding_source_reviewed",
            "all_linked_licenses_and_notices_reviewed","redistribution_terms_reviewed","normal_delay_dynamic_roots_reviewed",
            "native_probe_design_reviewed")),"sidecar-independent-review-incomplete")
    req(manifest.get("schema")==1 and manifest.get("native_tested") is False
        and manifest.get("redistribution_ready") is False and manifest.get("source_review_required") is True
        and manifest.get("complete_pe_closure_review_required") is True
        and manifest.get("ordinary_local_playback_requires_sidecars") is False,"sidecar-preparation-evidence-not-diagnostic")
    req(manifest.get("file_allowlist")==[name for name,_ in ROOTS],"sidecar-root-allowlist-mismatch")
    roots=[];rows=manifest["roots"]
    req(isinstance(rows,list) and len(rows)==len(ROOTS),"sidecar-root-count-mismatch")
    for (name,kind),row in zip(ROOTS,rows):
        expected=(sc.ENGINE_DLL_SHA,sc.ENGINE_DLL_SIZE,sc.ENGINE_COMMIT,sc.ENGINE_RELEASE) if kind=="dll" else (sc.USENET_SHA,sc.USENET_SIZE,sc.USENET_COMMIT,sc.USENET_RELEASE)
        req(row.get("basename")==name and row.get("kind")==kind and row.get("machine")=="x86_64"
            and (row["sha256"],row["size"],row["source_commit"],row["release"])==expected,"sidecar-root-pin-drift")
        if kind=="dll":req(row.get("expected_api")==sc.ENGINE_API and row.get("upstream_inbox_allowlist")==sc.ENGINE_INBOX.pattern,"sidecar-api-pin-mismatch")
        item=exact(stage,name,row["sha256"]);req(item.stat().st_size==row["size"] and validator.pe_machine(item,kind=="dll")==0x8664,"sidecar-wrong-machine-or-size")
        observed=sc.engine_imports(item.read_bytes()) if kind=="dll" else sc.pe_imports(item.read_bytes(),False)
        req(observed==row["imports"] and set(validator.pe_imports(item))==set(observed),"sidecar-import-observation-drift")
        roots.append(Root(name,item,kind,row["sha256"]))
    # Match the actual original notice inventory; exact bytes plus source pin for Usenet notices.
    pins=static.read_json(pins_path)
    expected_notices={"notices/engine/"+n for n in (*sc.ENGINE_LICENSES,"BUILD-INFO.txt")}|{"notices/usenet/"+n for n in pins}
    notice_entries=[];notice_names=set()
    for row in manifest["notice_allowlist"]:
        name=row["path"];req(name in expected_notices and name not in notice_names,"sidecar-notice-path-drift")
        item=exact(stage,name,row["sha256"]);req(item.stat().st_size==row["bytes"],"sidecar-notice-size-drift")
        if name.startswith("notices/usenet/"):sc.notice(item.read_bytes(),pins[name.removeprefix("notices/usenet/")])
        else:sc.notice(item.read_bytes())
        notice_names.add(name);notice_entries.append(("sidecar/"+name,item,row["sha256"]))
    req(notice_names==expected_notices,"sidecar-notice-coverage-incomplete")
    # No unexpected staged files or symlink/reparse paths, no arbitrary recursive copying.
    expected_files={"sidecars-manifest.json",*(name for name,_ in ROOTS),*notice_names}
    observed=set()
    for root,dirs,files in os.walk(stage,followlinks=False):
        for name in dirs:a.plain(Path(root)/name)
        for name in files:observed.add(a.file(Path(root)/name).relative_to(stage).as_posix())
    req(observed==expected_files,"sidecar-stage-layout-drift")
    evidence_rows=manifest["source_evidence"]
    verified=sc.source_evidence(source_root,{k:{field:v[field] for field in ("file","pin","sha256")} for k,v in evidence_rows.items()})
    req(verified==evidence_rows and review.get("source_evidence")==verified,"sidecar-source-review-mismatch")
    sources=[];source_names=set()
    for role,row in sorted(verified.items()):
        item=sc.file(source_root/row["file"],sc.SOURCE_LIMIT)
        req(item.suffix.lower() not in {".dll",".exe",".jar",".a",".lib"},"sidecar-source-component-not-source")
        source_names.add(item.name.casefold());sources.append((f"sidecar/source/{role}/{item.name}",item,row["sha256"]))
    nonshippable=[];seen=set()
    for row in review["private_review_evidence"]:
        role=row["role"];req(role in EVIDENCE and role not in seen,"sidecar-review-evidence-role-drift")
        name=row["file"];req("/" not in static.verify_path(name) and name.casefold() not in source_names,"sidecar-private-evidence-alias")
        item=exact(source_root,name,row["sha256"]);source_names.add(item.name.casefold());seen.add(role)
        nonshippable.append((role,item,row["sha256"]))
    req(seen==EVIDENCE,"sidecar-private-evidence-missing")
    req(not any(row[2] in {v[2] for v in nonshippable} for row in sources+notice_entries),"sidecar-private-evidence-content-alias")
    public={"status":"prepared-only-not-native-verified-not-redistribution-ready","roots":rows,
            "source_evidence":verified,"notices":manifest["notice_allowlist"],"review_sha256":review_sha,
            "nonshippable_evidence_hashes":{role:h for role,_,h in nonshippable}}
    def recheck():
        req(a.sha(review_path)==review_sha and a.sha(manifest_path)==manifest_sha and a.sha(pins_path)==review["notice_pins_sha256"],"sidecar-review-or-stage-drift")
        for root in roots:req(a.sha(root.path)==root.sha256,"sidecar-root-drift")
        for _,item,h in notice_entries+nonshippable:req(a.sha(item)==h,"sidecar-notice-or-evidence-drift")
        for _,item,h in sources:req(sc.hashfile(item)==h,"sidecar-source-drift")
    recheck()
    return StagedSidecars(tuple(roots),tuple(sources),tuple(notice_entries),public,tuple(nonshippable),recheck)


def common_roots(app,provider,validator,sidecars=None):
    """One typed closure contract covering EXE, libmpv, and optional two independent sidecar roots.

    Any non-inbox import must resolve to an exact reviewed adjacent DLL. The
    pinned package validator still owns Windows inbox and native details.
    """
    rows=[Root(app.name,app,'exe',provider.inventory['app_sha256'])]
    rows.extend(Root(r['name'],provider.runtime_dir/r['name'],'dll',r['sha256']) for r in provider.inventory['files'])
    if sidecars:rows.extend(sidecars.roots)
    req(len({r.name.casefold() for r in rows})==len(rows),"sidecar-common-root-collision")
    dlls={r.name:r.path for r in rows if r.kind=='dll'}
    req('libmpv-2.dll' in dlls and rows[0].name=='nuvio-gpui.exe',"sidecar-common-roots-required")
    for r in rows:
        req(a.sha(r.path)==r.sha256 and validator.pe_machine(r.path,r.kind=='dll')==0x8664,"sidecar-common-root-byte-machine-mismatch")
        req(all(validator.windows_inbox_import(n) or n in dlls for n in validator.pe_imports(r.path)),"sidecar-common-unresolved-import")
    for r in rows:
        if r.kind=='exe':validator.validate_windows_imports(r.path,sorted(dlls.items()))
    return tuple(rows)
