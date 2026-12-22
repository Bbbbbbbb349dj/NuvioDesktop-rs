"""Narrow first-party MPV adapter. Not a release entry point; no network or native execution.

Call only from the same authorized Windows runner guard and the shared mandatory
ZIP replay gate. The external reviewer must independently authenticate provenance,
source closure and redistribution rights; this adapter binds, not grants, those.
"""
from dataclasses import dataclass
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import stat
import zipfile

import audit as a

H = re.compile(r"[a-f0-9]{64}")
COMMIT = re.compile(r"[a-f0-9]{40}")
SEG = re.compile(r"[A-Za-z0-9][A-Za-z0-9_.+-]{0,180}")
RESERVED = {"CON", "PRN", "AUX", "NUL", *(f"COM{i}" for i in range(1,10)), *(f"LPT{i}" for i in range(1,10))}
MAX_UNPACKED = 512 * 1024**2
PROVIDER = "mpv-player/mpv-first-party-static-gpl-x64"
BDJ_JARS = {"libbluray-awt-j2se-1.5.1.jar", "libbluray-j2se-1.5.1.jar"}
SDK = {"include/mpv/client.h", "include/mpv/render.h", "include/mpv/render_d3d11.h",
       "include/mpv/render_gl.h", "include/mpv/stream_cb.h", "libmpv.dll.a"}
# Exact independent data-only archive inspection. Null SHA means intentionally unread.
# Full top-level SHA authenticates every byte; CRC is metadata, NOT a cryptographic digest.
OFFICIAL_MEMBERS = {
    "LICENSE.GPL": (17984,"586d4cf1","edaef632cbb643e4e7a221717a6c441a4c1a7c918e6e4d56debc3d8739b233f6","notice"),
    "build-details.md": (5793,"35ef5c27","e03a7330a5e30fe19dc3f824c7bde878faeefdfa246089caffba858eb548fdf7","documentation"),
    "libmpv-2.dll": (165215232,"b1ed79cb","a84e22ed22c0b6bb28152c4d05a7dfaff8cd21d0b621450cef9d76bf118ca014","runtime"),
    "include/mpv/client.h": (86136,"30d013c8",None,"withheld-sdk"),
    "include/mpv/render.h": (36146,"e787ce21",None,"withheld-sdk"),
    "include/mpv/render_d3d11.h": (4413,"005e502c",None,"withheld-sdk"),
    "include/mpv/render_gl.h": (7328,"e41ef4ed",None,"withheld-sdk"),
    "include/mpv/stream_cb.h": (9589,"94ec0228",None,"withheld-sdk"),
    "libmpv.dll.a": (91994,"2ebda9d5",None,"withheld-sdk"),
    "libbluray-awt-j2se-1.5.1.jar": (74094,"433086c8",None,"withheld-bdj"),
    "libbluray-j2se-1.5.1.jar": (809642,"9a04cc56",None,"withheld-bdj"),
}
OMITTED_ROLES = {"withheld-bdj", "withheld-sdk"}
CRC = re.compile(r"[a-f0-9]{8}")

@dataclass(frozen=True)
class ArchivePin:
    name: str
    sha256: str
    size: int
    mpv_commit: str
    run: int

RELEASE = ArchivePin(
    "libmpv-v0.42.0-dev-gaf4a2cd74-50751117642-x86_64-w64-mingw32-gpl.zip",
    "8a01b466b84188912ecbd615114039951043ad9b5d3ef05801b6754675372f8e", 68181259,
    "af4a2cd74959d5f734f3d772dae7362c661cf740", 50751117642)

@dataclass(frozen=True)
class BuildPin:
    # Must be established from immutable public producer evidence before enabling.
    job_id: int
    run_attempt: int
    recipe_commit: str
    image_digest: str
    ffmpeg_builder_commit: str
    ffmpeg_source_commit: str

# Verified read-only producer/job metadata; not proof of the complete source closure.
BUILD = BuildPin(156608059511, 1, RELEASE.mpv_commit,
    "5622d2b04699cf7390d1786bc63f942c8a99e6caa98eb3c43a81dfc202f4561c",
    "ffcad35d070bd4931eca7d11357d5bf17a106f5a", "a6e9c950d7ca1bba1d137795ffaf3d63366a5a95")

@dataclass(frozen=True)
class Prepared:
    runtime: Path
    inventory: dict
    source_entries: tuple
    public_provider_manifest: dict
    recheck: object
    private_evidence_paths: tuple


def require(c, label): a.require(c,label)
def digest(s):
    require(isinstance(s,str) and H.fullmatch(s), "invalid-provider-digest")
    return s


def verify_path(name):
    require(isinstance(name,str) and 0<len(name)<=512 and "\\" not in name
            and all(SEG.fullmatch(p) and not p.endswith(".") and p.split(".")[0].upper() not in RESERVED
                    for p in name.split("/")), "unsafe-provider-member-path")
    return name


def exact_file(root,name,h):
    require(verify_path(name)==name and "/" not in name,"provider-input-not-basename")
    f=a.file(root/name)
    require(f.parent==root and a.sha(f)==digest(h),"provider-input-hash-mismatch")
    return f


def read_json(path):
    def strict_pairs(pairs):
        d={}
        for k,v in pairs:
            require(k not in d,"duplicate-provider-review-key")
            d[k]=v
        return d
    require(path.stat().st_size<=4*1024**2,"provider-review-too-large")
    return json.loads(path.read_text(encoding="utf-8"),object_pairs_hook=strict_pairs)


def bind_review(approval, archive_pin, build_pin):
    require(isinstance(build_pin,BuildPin),"producer-pins-not-established")
    require(type(build_pin.job_id) is int and build_pin.job_id>0 and type(build_pin.run_attempt) is int
            and build_pin.run_attempt>0 and all(COMMIT.fullmatch(v) for v in
                (build_pin.recipe_commit,build_pin.ffmpeg_builder_commit,build_pin.ffmpeg_source_commit))
            and build_pin.recipe_commit==archive_pin.mpv_commit,"producer-source-pin-invalid")
    digest(build_pin.image_digest)
    require(approval.get("provider")==PROVIDER and approval.get("archive")==archive_pin.__dict__
            and approval.get("build")==build_pin.__dict__,"provider-or-build-pin-drift")
    require("package_sources" not in approval and "inventory" not in approval,"msys-review-not-valid-for-provider")
    review=approval["review"]
    require(review.get("approved") is True and review.get("scope")=="private-development-recipients"
            and isinstance(review.get("reviewer"),str) and 0<len(review["reviewer"])<=200
            and all(review.get(k) is True for k in (
                "exact_archive_provenance_authenticated", "immutable_builder_recipe_authenticated",
                "current_security_applicability_reviewed", "linked_ffmpeg_version_and_flags_reviewed",
                "complete_static_dependency_sources_reviewed", "notices_complete", "native_dependency_closure_reviewed",
                "runtime_loaded_components_reviewed", "redistribution_terms_reviewed", "libmpv_abi_reviewed"))
            and review.get("non_dll_runtime_required") is False
            and review.get("external_runtime_dll_required") is False,"provider-human-review-incomplete")
    # All reviewed ZIP members (including ignored headers/import lib/notice files) are exact.
    rows=approval["members"]
    require(isinstance(rows,list) and 1<=len(rows)<=128,"provider-member-review-missing")
    by_path={}
    for row in rows:
        require(set(row)=={"path","sha256","size","crc32","type","role"}
                and row["type"]=="regular" and isinstance(row["crc32"],str) and CRC.fullmatch(row["crc32"])
                and row["role"] in {"runtime","header","import-library","notice","documentation",*OMITTED_ROLES}, "provider-member-role-invalid")
        name=verify_path(row["path"])
        suffix=PurePosixPath(name).suffix.lower()
        require(row["role"]=="runtime" and PurePosixPath(name).name=="libmpv-2.dll"
                or row["role"]=="header" and suffix==".h"
                or row["role"]=="import-library" and suffix in {".a",".lib"}
                or row["role"]=="withheld-bdj" and name in BDJ_JARS
                or row["role"]=="withheld-sdk" and name in SDK
                or row["role"] in {"notice","documentation"} and suffix in {"", ".txt",".md",".rst", ".gpl", ".lgpl"}
                and (suffix!="" or PurePosixPath(name).name.upper().split(".")[0] in
                     {"LICENSE","COPYING","COPYRIGHT","NOTICE","README"}), "provider-member-format-invalid")
        require(name.casefold() not in {p.casefold() for p in by_path},"duplicate-provider-member")
        require(type(row["size"]) is int and 0<row["size"]<=MAX_UNPACKED,"provider-member-size-invalid")
        if row["role"] in OMITTED_ROLES:
            require(row["sha256"] is None,"provider-omitted-member-must-be-unread")
        else:digest(row["sha256"])
        by_path[name]=row
    if archive_pin==RELEASE:
        require({name:(row["size"],row["crc32"],row["sha256"],row["role"]) for name,row in by_path.items()}
                ==OFFICIAL_MEMBERS,"official-provider-member-metadata-pin-drift")
    sdk={row["path"] for row in rows if row["role"]=="withheld-sdk"}
    if sdk:
        require(sdk==SDK and review.get("feature_scope")=="local-and-stream-playback-development-no-bdj"
                and review.get("sdk_omission_in_development_scope_reviewed") is True
                and review.get("sdk_headers_and_import_library_not_runtime_reviewed") is True,
                "provider-sdk-withholding-not-explicitly-reviewed")
    withheld={row["path"] for row in rows if row["role"]=="withheld-bdj"}
    if withheld:
        require(withheld==BDJ_JARS and review.get("feature_scope")=="local-and-stream-playback-development-no-bdj"
                and review.get("bdj_unreachable_in_reviewed_app_routes") is True
                and review.get("bdj_omission_in_development_scope_reviewed") is True
                and isinstance(approval.get("app_route_review_commit"),str)
                and COMMIT.fullmatch(approval["app_route_review_commit"])
                and approval["app_route_review_commit"]==approval.get("project_source_commit"),
                "provider-bdj-withholding-not-explicitly-reviewed")
    runtime=[row for row in rows if row["role"]=="runtime"]
    require(len(runtime)==1,"provider-not-single-libmpv-runtime")
    require(sum(row["size"] for row in rows)<=MAX_UNPACKED,"provider-expanded-size-cap")
    return by_path,runtime[0]


def zip_members(archive, expected, dllrow, stage):
    # Never extract arbitrary names. The only output is a fixed single DLL into
    # a caller-created private scratch directory whose ancestors are non-reparse.
    stage=a.plain(stage)
    require(stage.is_dir() and not list(stage.iterdir()),"provider-stage-not-empty")
    target=stage/"libmpv-2.dll"
    with zipfile.ZipFile(archive) as z:
        files={};nodes={};directories=set()
        require(not z.comment,"unexpected-provider-zip-comment")
        for info in z.infolist():
            raw=info.orig_filename
            isdir=info.is_dir()
            name=verify_path(raw[:-1] if isdir else raw)
            kind=stat.S_IFMT(info.external_attr>>16)
            require(raw==info.filename and info.flag_bits & 1 == 0
                    and info.compress_type in (zipfile.ZIP_STORED,zipfile.ZIP_DEFLATED)
                    and kind in (0,stat.S_IFDIR if isdir else stat.S_IFREG)
                    and not (info.create_system==0 and info.external_attr & 0x400),
                    "provider-zip-member-not-regular")
            key=name.casefold()
            require(key not in nodes,"duplicate-provider-zip-member")
            nodes[key]=(name,isdir)
            if isdir:
                require(info.file_size==0,"provider-directory-has-data")
                directories.add(name);continue
            row=expected.get(name)
            require(row is not None and row["size"]==info.file_size
                    and row["crc32"]==f"{info.CRC:08x}","unexpected-provider-member")
            files[name]=info
        require(set(files)==set(expected) and len(nodes)<=256,"provider-member-set-drift")
        for name in nodes.values():
            path,isdir=name
            for parent in PurePosixPath(path).parents:
                if parent==PurePosixPath('.'):continue
                recorded=nodes.get(str(parent).casefold())
                require(recorded is None or recorded==(str(parent),True),"provider-zip-path-collision")
        # Also refuse case-ambiguous implicit directory paths.
        paths={}
        for name in nodes.values():
            for path in [PurePosixPath(name[0]), *PurePosixPath(name[0]).parents]:
                s=str(path); require(paths.setdefault(s.casefold(),s)==s,"provider-case-collision")
        require(all(any(f.startswith(d+"/") for f in files) for d in directories),"unexpected-empty-provider-directory")
        require(sum(i.file_size for i in files.values())<=MAX_UNPACKED,"provider-expanded-size-cap")
        for name, info in files.items():
            if expected[name]["role"] in OMITTED_ROLES:
                # Deliberately never open these data payloads (including no testzip()).
                # Central metadata is bound to the exact full archive SHA checked outside.
                continue
            h=hashlib.sha256();size=0
            # No payload other than the exact reviewed DLL is written.
            with z.open(info) as src:
                if name==dllrow["path"]:
                    with target.open("xb") as dst:
                        while block:=src.read(1024**2):
                            size+=len(block);require(size<=info.file_size,"provider-expanded-size-drift")
                            h.update(block);dst.write(block)
                else:
                    while block:=src.read(1024**2):
                        size+=len(block);require(size<=info.file_size,"provider-expanded-size-drift")
                        h.update(block)
            require(size==info.file_size and h.hexdigest()==expected[name]["sha256"],"provider-member-hash-drift")
    require(a.sha(target)==dllrow["sha256"],"provider-runtime-write-drift")
    return target


def static_imports(exe,dll,validator):
    require(validator.pe_machine(exe,False)==validator.pe_machine(dll,True)==0x8664,"provider-wrong-machine")
    # The existing pinned native validator enumerates both normal AND delay imports.
    # Do not replace it by a permissive import-only mock in production.
    for f in (exe,dll):
        require(all(validator.windows_inbox_import(n) for n in validator.pe_imports(f)),
                "provider-external-runtime-import-use-signed-package-route")
    validator.validate_windows_imports(exe,[("libmpv-2.dll",dll)])


def reviewed_sources(approval,root,build):
    roles={"mpv-source","mpv-recipe","ffmpeg-source","ffmpeg-recipe","dependency-manifest",
           "corresponding-source","patches","build-scripts","license-notices"}
    mandatory={"mpv-source","mpv-recipe","ffmpeg-source","ffmpeg-recipe","dependency-manifest","build-scripts","license-notices"}
    rows=approval["source_components"]
    require(isinstance(rows,list) and len(mandatory)<=len(rows)<=256,"provider-source-components-missing")
    found=set();paths=set();entries=[];public=[]
    for row in rows:
        role=row["role"]
        require(role in roles and row.get("exact_correspondence_reviewed") is True
                and row.get("immutable_origin_reviewed") is True and row.get("redistribution_reviewed") is True,
                "provider-source-component-unreviewed")
        f=exact_file(root,row["file"],row["sha256"])
        require(f.name.casefold() not in {PurePosixPath(n).name.casefold() for n in BDJ_JARS|SDK}
                and f.suffix.lower() not in {".dll",".exe",".jar",".a",".lib"}
                and f.name!=RELEASE.name,"provider-source-not-redistributable-input-kind")
        require(f.name.casefold() not in paths,"provider-source-component-collision")
        paths.add(f.name.casefold());found.add(role)
        commit=row.get("commit")
        require(commit is None or isinstance(commit,str) and COMMIT.fullmatch(commit),"provider-source-commit-unpinned")
        if role in {"mpv-source","mpv-recipe"}:require(commit==build.recipe_commit,"provider-mpv-source-drift")
        if role=="ffmpeg-source":require(commit==build.ffmpeg_source_commit,"provider-ffmpeg-source-drift")
        if role=="ffmpeg-recipe":require(commit==build.ffmpeg_builder_commit,"provider-ffmpeg-recipe-drift")
        # Non-Git sources are pinned by reviewed exact versioned URL + byte digest.
        url=row["url"]
        require(isinstance(url,str) and re.fullmatch(r"https://[A-Za-z0-9.-]+/[A-Za-z0-9_+./%~=-]+",url)
                and not any(x.lower() in {"..","latest","main","master","head","git-release"} for x in url.split("/")),
                "provider-mutable-source-origin")
        if commit is not None:require(commit in url,"provider-source-url-not-commit-pinned")
        entries.append((f"provider/{role}/{f.name}",f,row["sha256"]))
        public.append({k:row[k] for k in ("role","file","sha256","url")}|{"commit":commit})
    require(mandatory<=found,"provider-source-component-role-missing")
    # Independent evidence is review-input only; verify exact bytes but do not ship private review artifacts.
    evidence=approval["private_review_evidence"]
    mandatory_evidence={"hosted-artifact-provenance","producer-image-provenance","source-dependency-inventory",
                        "linked-runtime-build-and-abi","security-review","rights-review"}
    if any(row["role"]=="withheld-bdj" for row in approval["members"]):mandatory_evidence.add("app-bdj-route-reachability-review")
    if any(row["role"]=="withheld-sdk" for row in approval["members"]):mandatory_evidence.add("sdk-omission-review")
    require(isinstance(evidence,list) and {e["role"] for e in evidence}==mandatory_evidence
            and len(evidence)==len(mandatory_evidence),"provider-evidence-role-missing")
    hashes={}
    for e in evidence:
        f=exact_file(root,e["file"],e["sha256"])
        require(f.name.casefold() not in paths,"provider-evidence-source-collision")
        paths.add(f.name.casefold());hashes[e["role"]]=e["sha256"]
    return tuple(entries),public,hashes


def _prepare(exe,archive,review_file,review_sha,source_root,stage,validator,archive_pin,build_pin,project_commit):
    # Internal injectable pin exists solely for unit tests. Production calls prepare().
    exe=a.file(exe);archive=a.file(archive);review_file=a.file(review_file);source_root=a.plain(source_root)
    require(archive.name==archive_pin.name and archive.stat().st_size==archive_pin.size
            and a.sha(archive)==archive_pin.sha256,"provider-release-archive-pin-mismatch")
    require(a.sha(review_file)==digest(review_sha),"provider-review-pin-mismatch")
    approval=read_json(review_file)
    require(isinstance(project_commit,str) and COMMIT.fullmatch(project_commit)
            and approval.get("project_source_commit")==project_commit
            and approval.get("app_sha256")==a.sha(exe),"provider-review-project-or-app-drift")
    members,dllrow=bind_review(approval,archive_pin,build_pin)
    entries,public,hashes=reviewed_sources(approval,source_root,build_pin)
    dll=zip_members(archive,members,dllrow,stage)
    static_imports(exe,dll,validator)
    inventory={"app_sha256":a.sha(exe),"files":[{"name":"libmpv-2.dll","sha256":dllrow["sha256"]}],"dynamic_roots":[]}
    manifest={"provider":PROVIDER,"archive":archive_pin.__dict__.copy(),"build":build_pin.__dict__.copy(),
              "members":list(members.values()),"source_components":public,"review_evidence_sha256":hashes,
              "feature_scope":approval["review"].get("feature_scope","single-dll-development-review"),
              "app_route_review_commit":approval.get("app_route_review_commit"),
              "withheld_bdj_members":sorted(row["path"] for row in members.values() if row["role"]=="withheld-bdj"),
              "withheld_sdk_members":sorted(row["path"] for row in members.values() if row["role"]=="withheld-sdk"),
              "omission_evidence":"whole archive SHA-256 binds central metadata; null member SHA denotes unread payload"}
    def recheck():
        require(a.sha(archive)==archive_pin.sha256 and a.sha(review_file)==review_sha
                and a.sha(exe)==inventory["app_sha256"] and a.sha(dll)==dllrow["sha256"],"provider-input-drift")
        require(reviewed_sources(approval,source_root,build_pin)[1:]==(public,hashes),"provider-source-drift")
        static_imports(exe,dll,validator)
    recheck()
    private_paths=tuple(root for root in (source_root/e["file"] for e in approval["private_review_evidence"]))
    return Prepared(dll,inventory,entries,manifest,recheck,private_paths)


def prepare(exe,archive,review_file,review_sha,source_root,stage,validator,project_commit):
    return _prepare(exe,archive,review_file,review_sha,source_root,stage,validator,RELEASE,BUILD,project_commit)
