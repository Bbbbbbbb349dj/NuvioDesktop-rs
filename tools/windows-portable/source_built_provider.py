"""Reviewed local source-built Windows core runtime; no build/download/approval authority."""
from dataclasses import dataclass
from pathlib import Path
import re
import urllib.parse
import audit as a
import static_provider as static
import source_built_privacy as privacy

PROVIDER="source-built"
FLAGS=("lgpl_or_compatible_only","software_render_api","native_wasapi","schannel",
       "h264_aac","no_unreviewed_external_features")
ROLES={"source","recipe","license","patch","generated-source","build-script","dependency-manifest"}
EVIDENCE={"source-build-provenance","linked-component-inventory","toolchain-and-flags",
          "source-correspondence-review","security-review","rights-review","runtime-dynamic-and-abi-review"}
NAME=re.compile(r"[a-z0-9][a-z0-9_.+-]{0,100}")
VERSION=re.compile(r"[A-Za-z0-9][A-Za-z0-9_.+:~-]{0,100}")
ORIGIN_PATH=re.compile(r"/[A-Za-z0-9_.+/%~-]+")
SHA=re.compile(r"[a-f0-9]{64}")

def req(c,reason):a.require(c,reason)
def digest(v):
    req(isinstance(v,str) and SHA.fullmatch(v),"source-built-invalid-hash")
    return v
def keys(row,fields):
    req(isinstance(row,dict) and set(row)==set(fields.split()),"source-built-record-schema")
def positive(v):return type(v) is int and v>0
def fs(root,row,used):
    keys(row,"file sha256 bytes")
    name=row["file"]
    req(static.verify_path(name)==name and "/" not in name and
        name.casefold() not in used and positive(row["bytes"]),"source-built-file-or-alias")
    path=static.exact_file(root,name,digest(row["sha256"]))
    req(path.stat().st_size==row["bytes"] and path.suffix.casefold() not in
        {".dll",".exe",".jar",".lib",".a",".so",".pdb",".msi",".obj",".o"},"source-built-source-input-kind")
    # Reject same filesystem identity through another basename, too.
    st=path.stat()
    req(st.st_nlink==1,"source-built-hardlink-input")
    used.add(name.casefold())
    return path

def origin(url):
    req(isinstance(url,str) and len(url)<=512,"source-built-origin")
    p=urllib.parse.urlsplit(url)
    req(p.scheme=="https" and re.fullmatch(r"[a-zA-Z0-9.-]+",p.netloc) and
        p.hostname and "." in p.hostname and not p.query and not p.fragment and
        ORIGIN_PATH.fullmatch(p.path) and ".." not in p.path.split("/"),"source-built-origin")

@dataclass(frozen=True)
class Prepared:
    inventory:dict
    runtime_dir:Path
    source_entries:tuple
    public_provider_manifest:dict
    private_evidence_paths:tuple
    recheck:object

def prepare(exe,root,review_file,review_sha,source_root,validator,commit):
    """No root walk beyond exact flat DLL inventory. Source and review bytes are explicit."""
    root=a.plain(root);source_root=a.plain(source_root)
    manifest_path=a.file(root/"runtime-build.json")
    privacy_path=a.file(root/privacy.RECEIPT_NAME)
    runtime=a.plain(root/"runtime")
    review_file=a.file(review_file)
    req(review_file.parent==root and review_file.name=="provider-review.json" and
        {v.name for v in root.iterdir()}=={"provider-review.json","runtime-build.json","runtime",privacy.RECEIPT_NAME} and
        runtime.is_dir() and a.sha(review_file)==digest(review_sha),"source-built-root-or-review")
    req(not source_root.is_relative_to(root) and not root.is_relative_to(source_root),
        "source-built-source-root-alias")

    def snapshot():
        req(a.sha(review_file)==review_sha,"source-built-review-drift")
        review=static.read_json(review_file);m=static.read_json(manifest_path)
        keys(review,"provider manifest_sha256 privacy_receipt_sha256 project_commit app_sha256 review private_evidence")
        req(review["provider"]==PROVIDER and review["manifest_sha256"]==a.sha(manifest_path) and
            review["project_commit"]==commit and re.fullmatch(r"[a-f0-9]{40}",commit) and
            review["app_sha256"]==a.sha(exe),"source-built-review-binding")
        human=review["review"]
        required=("approved","complete_corresponding_source_reviewed","exact_binary_build_reviewed",
                  "redistribution_terms_reviewed","notices_complete_reviewed","runtime_dynamic_roots_complete_reviewed",
                  "source_origins_and_authentication_reviewed","security_applicability_reviewed",
                  "software_only_scope_reviewed","libmpv_abi_2_reviewed","runtime_privacy_receipt_reviewed")
        keys(human,"scope non_dll_runtime_required reviewer "+ " ".join(required))
        req(human["scope"]=="private-development-recipients" and
            human["non_dll_runtime_required"] is False and
            isinstance(human["reviewer"],str) and 0<len(human["reviewer"])<=200 and
            all(human[k] is True for k in required),"source-built-review-incomplete")

        keys(m,"schema provider target build_flags toolchain components dlls dynamic_roots")
        req(type(m["schema"]) is int and m["schema"]==1 and m["provider"]==PROVIDER and
            m["target"]=="x86_64-w64-mingw32ucrt","source-built-target")
        keys(m["build_flags"]," ".join(FLAGS))
        req(all(m["build_flags"][f] is True for f in FLAGS),"source-built-build-flags")
        tool=m["toolchain"]
        keys(tool,"target compiler version source_receipt config_receipt")
        req(tool["target"]==m["target"] and isinstance(tool["compiler"],str) and NAME.fullmatch(tool["compiler"])
            and isinstance(tool["version"],str) and VERSION.fullmatch(tool["version"]),"source-built-toolchain")
        used=set();private=[];entries=[];component_map={}
        # These receipts are private review material, not corresponding-source files.
        for key in ("source_receipt","config_receipt"):
            private.append(fs(source_root,tool[key],used))
        req(isinstance(review["private_evidence"],list) and len(review["private_evidence"])==len(EVIDENCE),
            "source-built-evidence-count")
        evidence={}
        for record in review["private_evidence"]:
            keys(record,"role input")
            role=record["role"]
            req(role in EVIDENCE and role not in evidence,"source-built-evidence-role")
            private.append(fs(source_root,record["input"],used))
            evidence[role]=record["input"]["sha256"]
        req(isinstance(m["components"],list) and 1<=len(m["components"])<=128,
            "source-built-component-count")
        for comp in m["components"]:
            keys(comp,"id version source_origin build_recipe_sha256 source_sha256 files")
            ident=comp["id"];version=comp["version"]
            req(isinstance(ident,str) and NAME.fullmatch(ident) and ident not in component_map and
                isinstance(version,str) and VERSION.fullmatch(version),"source-built-component-id")
            origin(comp["source_origin"])
            req(isinstance(comp["files"],list) and 3<=len(comp["files"])<=64,
                "source-built-component-files")
            roles={}
            for rec in comp["files"]:
                keys(rec,"role input")
                role=rec["role"]
                req(role in ROLES,"source-built-component-file-role")
                item=fs(source_root,rec["input"],used)
                roles.setdefault(role,[]).append(rec["input"]["sha256"])
                entries.append((f"source-built/{ident}/{item.name}",item,rec["input"]["sha256"]))
            req(roles.get("source")==[digest(comp["source_sha256"])] and
                roles.get("recipe")==[digest(comp["build_recipe_sha256"])] and roles.get("license"),
                "source-built-source-recipe-notice-coverage")
            component_map[ident]=comp

        dlls=m["dlls"];names=set();referenced=set();observed=[]
        req(isinstance(dlls,list) and 1<=len(dlls)<=a.MAX_FILES,"source-built-dll-count")
        for row in dlls:
            keys(row,"name bytes sha256 component version source_sha256 build_recipe_sha256 linked_components imports")
            name=row["name"]
            req(isinstance(name,str) and name==name.casefold() and validator.DLL_NAME.fullmatch(name) and
                static.verify_path(name)==name and "/" not in name and not validator.windows_inbox_import(name) and
                name not in names and name!="mpv-2.dll","source-built-dll-name")
            names.add(name)
            item=static.exact_file(runtime,name,digest(row["sha256"]))
            req(positive(row["bytes"]) and item.stat().st_size==row["bytes"] and item.stat().st_nlink==1 and
                validator.pe_machine(item,True)==0x8664,"source-built-dll-machine-or-length")
            comp=component_map.get(row["component"])
            req(comp is not None and all(row[k]==comp[k] for k in ("version","source_sha256","build_recipe_sha256")),
                "source-built-binary-source-binding")
            linked=row["linked_components"]
            req(isinstance(linked,list) and len(linked)==len(set(linked)) and set(linked)<=set(component_map),
                "source-built-unknown-linked-component")
            referenced.update([row["component"],*linked])
            imports=sorted({n.casefold() for n in validator.pe_imports(item)})
            req(row["imports"]==imports and all(validator.DLL_NAME.fullmatch(n) for n in imports),
                "source-built-observed-import-drift")
            observed.append(row)
        req("libmpv-2.dll" in names and {"mpv","ffmpeg"}<=set(component_map) and
            set(component_map)==referenced and {x.name for x in runtime.iterdir()}==names and
            sum(r["bytes"] for r in observed)<=2*1024**3,"source-built-binary-or-component-coverage")
        root_mpv=next(r for r in observed if r["name"]=="libmpv-2.dll")
        req(root_mpv["component"]=="mpv","source-built-libmpv-source-owner")
        # No compiler-support copy is accepted as evidence of source correspondence.
        # When this actual dependency is present, bind it to a reviewed mingw-w64
        # component, not merely to the compiler tools receipt.
        if "libwinpthread-1.dll" in names:
            winpthread=next(r for r in observed if r["name"]=="libwinpthread-1.dll")
            req(winpthread["component"] in {"winpthreads","mingw-w64"},
                "source-built-winpthread-source-owner")
        # Build receipt is written by the source-build lane and independently reviewed,
        # not generated by this packaging provider. Bind its declared exact argv,
        # compiler identity, source inputs and linked output bytes to the inventory.
        receipt=static.read_json(private[1])
        keys(receipt,"schema target compiler version compiler_sha256 build_flags components")
        req(type(receipt["schema"]) is int and receipt["schema"]==1 and
            all(receipt[k]==tool[k] for k in ("target","compiler","version")) and
            receipt["build_flags"]==m["build_flags"],"source-built-config-receipt-toolchain")
        digest(receipt["compiler_sha256"])
        req(isinstance(receipt["components"],list) and len(receipt["components"])==len(component_map),
            "source-built-config-component-count")
        config_seen=set()
        for row in receipt["components"]:
            keys(row,"id version source_sha256 build_recipe_sha256 configure_argv build_argv output_sha256")
            ident=row["id"];comp=component_map.get(ident)
            req(comp is not None and ident not in config_seen and
                all(row[k]==comp[k] for k in ("version","source_sha256","build_recipe_sha256")),
                "source-built-config-component-binding")
            config_seen.add(ident)
            for field in ("configure_argv","build_argv"):
                argv=row[field]
                req(isinstance(argv,list) and 1<=len(argv)<=256 and
                    all(isinstance(v,str) and 0<len(v)<=4096 and not any(ord(ch)<32 for ch in v) for v in argv),
                    "source-built-config-argv")
            expected={r["name"]:r["sha256"] for r in observed if r["component"]==ident}
            req(row["output_sha256"]==expected,"source-built-config-output-binding")
        req(config_seen==set(component_map),"source-built-config-component-coverage")
        # No wildcard or ambient dependency. Explicit dynamic roots are reviewed, and
        # each unlisted non-inbox import must be found in the exact adjacent DLL set.
        dynamic=m["dynamic_roots"]
        req(isinstance(dynamic,list) and len(dynamic)<=64 and len(set(dynamic))==len(dynamic)
            and set(dynamic)<=names,"source-built-dynamic-root-coverage")
        req(validator.pe_machine(exe,False)==0x8664,"source-built-app-machine")
        by_name={r["name"]:r for r in observed}
        todo={"libmpv-2.dll",*dynamic};seen=set()
        def add(imports):
            for raw in imports:
                n=raw.casefold()
                if validator.windows_inbox_import(n):continue
                req(n in names,"source-built-missing-non-inbox-import")
                if n not in seen:todo.add(n)
        add(validator.pe_imports(exe))
        while todo:
            name=todo.pop()
            if name in seen:continue
            seen.add(name);add(by_name[name]["imports"])
        req(seen==names,"source-built-unreferenced-dll")
        validator.validate_windows_imports(exe,[(n,runtime/n) for n in sorted(names)])
        # A builder-side count-only receipt must have been independently reviewed
        # and pinned. The verifier never receives the private marker strings, and
        # cannot certify the completeness of the nominated roots or any rights.
        try:
            privacy_binding=privacy.verify_receipt(
                privacy_path,digest(review["privacy_receipt_sha256"]),
                review["manifest_sha256"],runtime,observed)
        except (ValueError,OSError,TypeError):
            raise ValueError("source-built-runtime-privacy-refused") from None
        inventory={"app_sha256":a.sha(exe),"files":sorted(observed,key=lambda r:r["name"]),
                   "dynamic_roots":dynamic}
        # Output references only explicit reviewed public-source files and hashes, not
        # private evidence filenames, reviewer identities or machine-local paths.
        pub={"target":m["target"],"feature_scope":"software-only-core-development",
             "manifest_sha256":review["manifest_sha256"],"build_flags":m["build_flags"],
             "toolchain":{"target":tool["target"],"compiler":tool["compiler"],"version":tool["version"],
                          "source_receipt_sha256":tool["source_receipt"]["sha256"],
                          "config_receipt_sha256":tool["config_receipt"]["sha256"]},
             "components":m["components"],"evidence_sha256":evidence,
             "runtime_privacy":privacy_binding}
        return inventory,tuple(entries),pub,tuple(private)

    result=snapshot()
    def recheck():
        req(a.sha(review_file)==review_sha and
            {v.name for v in root.iterdir()}=={"provider-review.json","runtime-build.json","runtime",privacy.RECEIPT_NAME} and
            snapshot()==result,"source-built-input-drift")
    recheck()
    inv,entries,pub,private=result
    return Prepared(inv,runtime,entries,pub,private,recheck)
