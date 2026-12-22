"""Generate deterministic *drafts* from explicitly selected local build receipts.

No network, checkout archive, runtime DLL reads, execution or approval generation.
Only the caller's pinned plan enumerates source/evidence filenames.
"""
from pathlib import Path
import argparse
import hashlib
import json
import re
import sys
import tempfile
import audit as a
import static_provider as static
import source_built_provider as provider
import portable_fixture_pack as pack
import stored_codec_fixture as stored

TARGET="x86_64-w64-mingw32ucrt"
HEX40=re.compile(r"[a-f0-9]{40}")
DLL=re.compile(r"[a-z0-9][a-z0-9_.+-]{0,122}[.]dll")
PROVIDER_CHECKS=("approved","complete_corresponding_source_reviewed","exact_binary_build_reviewed",
                 "redistribution_terms_reviewed","notices_complete_reviewed","runtime_dynamic_roots_complete_reviewed",
                 "source_origins_and_authentication_reviewed","security_applicability_reviewed",
                 "software_only_scope_reviewed","libmpv_abi_2_reviewed","runtime_privacy_receipt_reviewed")
COMMON_CHECKS=("approved","corresponding_source_complete","notices_complete","native_dependency_closure_reviewed",
               "runtime_loaded_components_reviewed","redistribution_terms_reviewed")
FIXTURE_CHECKS=("project_owned_generated_media_reviewed","no_external_or_user_media_reviewed",
                "actual_linux_double_encode_evidence_reviewed","recipe_and_raw_source_reviewed",
                "test_only_not_redistributed","rights_reviewed")
# Source inputs must be source/evidence material, not runtime/tool executable files.
DENIED={".dll",".exe",".jar",".lib",".a",".so",".pdb",".msi",".obj",".o",".com",".sys"}
req=provider.req
keys=provider.keys
digest=provider.digest

def encoded(value):
    return (json.dumps(value,sort_keys=True,indent=2,ensure_ascii=True,allow_nan=False)+"\n").encode("utf-8")
def hash_bytes(raw):return hashlib.sha256(raw).hexdigest()
def result_ref(name,value):
    raw=encoded(value);return {"file":name,"bytes":len(raw),"sha256":hash_bytes(raw)}
def disjoint(a,b):return not a.is_relative_to(b) and not b.is_relative_to(a)
def clean_name(name):
    req(static.verify_path(name)==name and "/" not in name and Path(name).suffix.casefold() not in DENIED,
        "draft-input-must-be-explicit-source-basename")
    return name

class Inputs:
    def __init__(self,root,plan_path):
        self.root=a.plain(root);self.plan_path=plan_path;self.refs={};self.receipt_bundles={}
        req(self.root.is_dir(),"draft-source-dir")
    def select(self,selected):
        # The pinned selection plan is the caller's explicit file allowlist.
        # Optional expected digest is checked when source-team receipt provides it.
        req(isinstance(selected,dict) and set(selected) in ({"file"},{"file","sha256"},{"file","sha256","bytes"}),
            "draft-selected-input-schema")
        name=clean_name(selected["file"])
        req(name.casefold() not in self.refs,"draft-duplicate-selection")
        path=a.file(self.root/name)
        req(path!=self.plan_path and path.stat().st_nlink==1,"draft-input-alias")
        ref={"file":name,"bytes":path.stat().st_size,"sha256":a.sha(path)}
        req(all(ref[k]==v for k,v in selected.items()),"draft-selected-input-drift")
        self.refs[name.casefold()]=(path,ref)
        return path,ref
    def component_receipt(self,selected,ident):
        if not isinstance(selected,dict) or "record" not in selected:
            path,ref=self.select(selected)
            return static.read_json(path),ref
        # A single authored aggregate receipt may explicitly supply multiple
        # components, without copying or splitting it into temporary JSON files.
        # It is the only allowed reuse of an input basename. A receipt bundle
        # cannot alias source, recipe, license, project or review roles.
        req(selected["record"]==ident,"draft-receipt-record-owner")
        file_selection={k:v for k,v in selected.items() if k!="record"}
        name=clean_name(file_selection.get("file"))
        key=name.casefold()
        if key not in self.receipt_bundles:
            path,ref=self.select(file_selection)
            bundle=static.read_json(path)
            keys(bundle,"compiler_version records scope target")
            req(bundle["target"]==TARGET and isinstance(bundle["compiler_version"],str) and
                0<len(bundle["compiler_version"])<=256 and isinstance(bundle["scope"],str) and
                0<len(bundle["scope"])<=512 and isinstance(bundle["records"],list) and
                1<=len(bundle["records"])<=128,"draft-receipt-bundle")
            records={}
            for r in bundle["records"]:
                req(isinstance(r,dict) and isinstance(r.get("id"),str) and provider.NAME.fullmatch(r["id"]) and
                    r["id"] not in records,"draft-receipt-bundle-component")
                records[r["id"]]=r
            self.receipt_bundles[key]=(ref,records,set())
        ref,records,used=self.receipt_bundles[key]
        req(set(file_selection) in ({"file"},{"file","sha256"},{"file","sha256","bytes"}) and
            all(ref[k]==v for k,v in file_selection.items()) and ident in records and ident not in used,
            "draft-receipt-bundle-selection")
        used.add(ident)
        return records[ident],ref
    def recheck(self):
        for path,ref in self.refs.values():
            req(a.sha(path)==ref["sha256"] and path.stat().st_size==ref["bytes"],"draft-input-changed")

def flags(value):
    keys(value," ".join(provider.FLAGS))
    req(all(type(v) is bool for v in value.values()),"draft-feature-observations")
    return value

def dll_names(values):
    req(isinstance(values,list) and len(values)<=a.MAX_FILES and
        all(isinstance(n,str) and DLL.fullmatch(n) for n in values) and
        len(set(values))==len(values),"draft-dll-name-set")
    return sorted(values)

def import_names(values):
    req(isinstance(values,list) and len(values)<=4096 and
        all(isinstance(n,str) and DLL.fullmatch(n.casefold()) for n in values),
        "draft-import-name-set")
    return sorted(set(n.casefold() for n in values))

def argv(values):
    req(isinstance(values,list) and 1<=len(values)<=256 and
        all(isinstance(v,str) and 0<len(v)<=4096 and not any(ord(ch)<32 for ch in v) for v in values),
        "draft-actual-argv-required")
    return values

def metadata_link_receipt(receipt):
    """Parse existing cross-linked FFmpeg producer receipt, never claim PE closure."""
    keys(receipt,"dlls scope")
    req(isinstance(receipt["scope"],str) and 0<len(receipt["scope"])<=512 and
        isinstance(receipt["dlls"],list) and 1<=len(receipt["dlls"])<=a.MAX_FILES,"draft-link-receipt")
    names=[];rows=[]
    for row in receipt["dlls"]:
        keys(row,"bytes format name sha256 static_import_names")
        name=row["name"]
        req(isinstance(name,str) and DLL.fullmatch(name) and row["format"]=="pei-x86-64" and
            provider.positive(row["bytes"]),"draft-link-receipt-dll")
        names.append(name)
        rows.append({"name":name,"bytes":row["bytes"],"sha256":digest(row["sha256"]),
                     "recorded_static_import_names":import_names(row["static_import_names"])})
    dll_names(names)
    return {"scope":"cross-link receipt metadata only; target files, delay imports, playback and rights not verified",
            "dlls":sorted(rows,key=lambda x:x["name"]),"bytes":sum(r["bytes"] for r in rows),
            "candidate_peer_imports":sorted({n for r in rows for n in r["recorded_static_import_names"] if n in names})}

def build_drafts(plan,inputs,tools_root):
    keys(plan,"schema target features toolchain components dynamic_roots project private_evidence")
    req(type(plan["schema"]) is int and plan["schema"]==1 and plan["target"]==TARGET,"draft-plan-target")
    features=flags(plan["features"]);tool=plan["toolchain"]
    keys(tool,"compiler version compiler_sha256 source_receipt")
    req(isinstance(tool["compiler"],str) and provider.NAME.fullmatch(tool["compiler"]) and
        isinstance(tool["version"],str) and provider.VERSION.fullmatch(tool["version"]),"draft-toolchain")
    compiler_hash=digest(tool["compiler_sha256"])
    _,compiler_receipt=inputs.select(tool["source_receipt"])
    req(isinstance(plan["components"],list) and 1<=len(plan["components"])<=128,"draft-components")
    comps=[];config=[];dlls=[];source_build_receipts=[];ids=set();dll_set=set()
    for comp in sorted(plan["components"],key=lambda c:c["id"]):
        keys(comp,"id version source_origin files build_receipt")
        ident=comp["id"];version=comp["version"]
        req(isinstance(ident,str) and provider.NAME.fullmatch(ident) and ident not in ids and
            isinstance(version,str) and provider.VERSION.fullmatch(version),"draft-component-identity")
        ids.add(ident);provider.origin(comp["source_origin"])
        req(isinstance(comp["files"],list) and 3<=len(comp["files"])<=64,"draft-component-file-count")
        rows=[];roles={}
        for selection in sorted(comp["files"],key=lambda x:(x["role"],x["input"]["file"])):
            keys(selection,"role input");role=selection["role"];req(role in provider.ROLES,"draft-source-role")
            _,ref=inputs.select(selection["input"])
            rows.append({"role":role,"input":ref});roles.setdefault(role,[]).append(ref)
        req(len(roles.get("source",[]))==len(roles.get("recipe",[]))==1 and roles.get("license"),
            "draft-source-recipe-notice-coverage")
        comp_row={"id":ident,"version":version,"source_origin":comp["source_origin"],
                  "source_sha256":roles["source"][0]["sha256"],"build_recipe_sha256":roles["recipe"][0]["sha256"],
                  "files":rows}
        comps.append(comp_row)
        receipt,build_ref=inputs.component_receipt(comp["build_receipt"],ident)
        keys(receipt,"schema target id version source_sha256 build_recipe_sha256 compiler_sha256 configure_argv build_argv dlls")
        req(type(receipt["schema"]) is int and receipt["schema"]==1 and receipt["target"]==TARGET and
            receipt["compiler_sha256"]==compiler_hash and
            all(receipt[k]==comp_row[k] for k in ("id","version","source_sha256","build_recipe_sha256")),
            "draft-component-build-receipt-binding")
        req(isinstance(receipt["dlls"],list) and len(receipt["dlls"])<=a.MAX_FILES,
            "draft-component-output-count")
        cfg={k:receipt[k] for k in ("id","version","source_sha256","build_recipe_sha256")}
        cfg.update(configure_argv=argv(receipt["configure_argv"]),build_argv=argv(receipt["build_argv"]),output_sha256={})
        for row in sorted(receipt["dlls"],key=lambda r:r["name"]):
            keys(row,"name bytes sha256 imports linked_components")
            name=row["name"]
            req(dll_names([name])==[name] and name not in dll_set and name!="mpv-2.dll" and
                provider.positive(row["bytes"]) and row["bytes"]<=a.MAX_BYTES,"draft-binary-output")
            dll_set.add(name);cfg["output_sha256"][name]=digest(row["sha256"])
            imports=import_names(row["imports"])
            req(imports==row["imports"],"draft-receipt-imports-not-normalized")
            linked=row["linked_components"]
            req(isinstance(linked,list) and len(set(linked))==len(linked) and
                all(isinstance(i,str) and provider.NAME.fullmatch(i) for i in linked),"draft-linked-components")
            dlls.append(dict(row,linked_components=sorted(linked),component=ident,version=version,
                             source_sha256=comp_row["source_sha256"],build_recipe_sha256=comp_row["build_recipe_sha256"]))
        config.append(cfg);source_build_receipts.append({"component":ident,"receipt":build_ref})
    req(len(dlls)<=a.MAX_FILES,"draft-dll-count")
    unknown_linked=sorted({n for row in dlls for n in row["linked_components"]}-ids)
    dynamic=dll_names(plan["dynamic_roots"])
    config_receipt={"schema":1,"target":TARGET,"compiler":tool["compiler"],"version":tool["version"],
                    "compiler_sha256":compiler_hash,"build_flags":features,"components":config}
    config_name="source-build-config.receipt.draft.json"
    req(config_name.casefold() not in inputs.refs,"draft-config-name-collision")
    manifest={"schema":1,"provider":provider.PROVIDER,"target":TARGET,"build_flags":features,
              "toolchain":{"target":TARGET,"compiler":tool["compiler"],"version":tool["version"],
                           "source_receipt":compiler_receipt,"config_receipt":result_ref(config_name,config_receipt)},
              "components":comps,"dlls":sorted(dlls,key=lambda r:r["name"]),"dynamic_roots":dynamic}
    proj=plan["project"]
    keys(proj,"git_commit app_sha256 source license notices console_inspector_sha256 package_script_sha256")
    req(isinstance(proj["git_commit"],str) and HEX40.fullmatch(proj["git_commit"]),"draft-project-commit")
    digest(proj["app_sha256"]);digest(proj["console_inspector_sha256"]);digest(proj["package_script_sha256"])
    _,project_source=inputs.select(proj["source"])
    _,license_ref=inputs.select(proj["license"])
    _,notices=inputs.select(proj["notices"])
    req(isinstance(plan["private_evidence"],list) and len(plan["private_evidence"])<=len(provider.EVIDENCE),
        "draft-private-evidence-count")
    evidence=[];seen=set()
    for e in sorted(plan["private_evidence"],key=lambda r:r["role"]):
        keys(e,"role input");r=e["role"]
        req(r in provider.EVIDENCE and r not in seen,"draft-private-evidence-role")
        seen.add(r);_,ref=inputs.select(e["input"]);evidence.append({"role":r,"input":ref})
    review={"provider":provider.PROVIDER,"manifest_sha256":hash_bytes(encoded(manifest)),
            "privacy_receipt_sha256":None,
            "project_commit":proj["git_commit"],"app_sha256":proj["app_sha256"],"private_evidence":evidence,
            "review":{"reviewer":"","scope":"DRAFT-NOT-AUTHORIZATION","non_dll_runtime_required":None,
                      **dict.fromkeys(PROVIDER_CHECKS,False)}}
    # These are only fixed project-owned tooling identities, never a project-tree read.
    root=a.plain(tools_root)
    helper_pins={key:a.sha(a.file(root/name)) for key,name in (
        ("source_built_provider_sha256","source_built_provider.py"),("probe_sha256","verify-portable-windows.ps1"),
        ("prepare_runtime_sha256","prepare_runtime.py"),("codec_fixture_sha256","codec_fixture.py"))}
    pack.canonical_inputs()  # fixed, project-owned test fixture; no runtime or arbitrary media input
    fixture={"mode":stored.MODE,"asset_sha256":pack.MP4_SHA,"receipt_sha256":pack.RECEIPT_SHA,
             "pack_sha256":a.sha(root/"portable_fixture_pack.py"),**pack.PINS,"source_avi_sha256":pack.RAW_SHA,
             **dict.fromkeys(FIXTURE_CHECKS,False)}
    common={"provider":provider.PROVIDER,"provider_review_sha256":hash_bytes(encoded(review)),
            "package_scope":"core-only","review":{"reviewer":"","scope":"DRAFT-NOT-AUTHORIZATION",
                         "non_dll_runtime_required":None,**dict.fromkeys(COMMON_CHECKS,False)},
            "inventory":{"app_sha256":proj["app_sha256"],"files":manifest["dlls"],"dynamic_roots":dynamic},
            "project_source":{"git_commit":proj["git_commit"],"file":project_source["file"],
                              "sha256":project_source["sha256"],"matches_executable_reviewed":False},
            "notices":{"file":notices["file"],"sha256":notices["sha256"]},
            "project_license_sha256":license_ref["sha256"],"console_inspector_sha256":proj["console_inspector_sha256"],
            "fixture_sha256":pack.RAW_SHA,"compressed_fixture_sha256":pack.MP4_SHA,"compressed_fixture_mode":stored.MODE,
            "stored_fixture":fixture,**helper_pins}
    gaps={"missing_core_components":sorted({"mpv","ffmpeg"}-ids),"missing_libmpv":"libmpv-2.dll" not in dll_set,
          "unknown_linked_components":unknown_linked,"unobserved_dynamic_roots":sorted(set(dynamic)-dll_set),
          "features_not_observed":sorted(k for k,v in features.items() if not v),
          "missing_review_evidence":sorted(provider.EVIDENCE-seen),
          "runtime_privacy_receipt_pending":True,
          "unselected_receipt_members":{ref["file"]:sorted(set(records)-used)
                                        for ref,records,used in inputs.receipt_bundles.values()
                                        if set(records)-used}}
    docs={"runtime-build.draft.json":manifest,config_name:config_receipt,
          "provider-review.draft.json":review,"common-review.draft.json":common}
    # Every file stays a draft. Build receipt source references are shown here for
    # reviewers; no arbitrary claims are inferred from cross-link metadata.
    report={"scope":"draft only; no authorization, native verification or rights supplied",
            "structural_gaps":gaps,"source_build_receipts":source_build_receipts,
            "dependency_review":{"imports_without_component_receipt":
                                 sorted({n for r in dlls for n in r["imports"]}-dll_set),
                                 "scope":"unclassified receipt imports, includes Windows inbox; exact native validator required"},
            "package_script_sha256":proj["package_script_sha256"],"project_license_sha256":license_ref["sha256"],
            "notice_index":{"runtime_notices":notices,"project_license":license_ref,
                            "components":[{"id":c["id"],"version":c["version"],
                                           "licenses":[r["input"] for r in c["files"] if r["role"]=="license"]}
                                          for c in comps]},
            "draft_files":{name:result_ref(name,val) for name,val in docs.items()}}
    docs["DRAFT-INDEX.json"]=report
    return docs

def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__);sub=parser.add_subparsers(dest="command",required=True)
    draft=sub.add_parser("draft");draft.add_argument("--plan",type=Path,required=True)
    draft.add_argument("--plan-sha256",required=True);draft.add_argument("--source-dir",type=Path,required=True)
    draft.add_argument("--output",type=Path,required=True)
    inspect=sub.add_parser("inspect-link-receipt");inspect.add_argument("--receipt",type=Path,required=True);inspect.add_argument("--sha256",required=True)
    opt=parser.parse_args(argv)
    if opt.command=="inspect-link-receipt":
        file=a.file(opt.receipt);req(a.sha(file)==digest(opt.sha256),"draft-link-receipt-pin")
        print(encoded(metadata_link_receipt(static.read_json(file))).decode(),end="");return
    plan_path=a.file(opt.plan);req(a.sha(plan_path)==digest(opt.plan_sha256),"draft-plan-pin")
    source_dir=a.plain(opt.source_dir);out=opt.output
    root=a.plain(Path(__file__).absolute().parent)
    req(source_dir.is_dir() and disjoint(source_dir,root),"draft-source-dir-must-be-separate")
    req(out.is_absolute() and out.name=="source-built-drafts" and a.plain(out.parent)==out.parent
        and not out.exists() and not out.is_symlink() and disjoint(out,source_dir) and
        disjoint(out,root) and disjoint(out,plan_path),"draft-output-must-be-fresh-separate")
    inputs=Inputs(source_dir,plan_path)
    docs=build_drafts(static.read_json(plan_path),inputs,root)
    inputs.recheck();req(a.sha(plan_path)==opt.plan_sha256,"draft-plan-changed")
    with tempfile.TemporaryDirectory(prefix="draft-preparation-",dir=out.parent) as tmp:
        stage=Path(tmp)/out.name;stage.mkdir()
        for name,value in docs.items():(stage/name).write_bytes(encoded(value))
        inputs.recheck();req(a.sha(plan_path)==opt.plan_sha256,"draft-plan-changed")
        req(not out.exists() and not out.is_symlink(),"draft-output-appeared")
        stage.rename(out)
    print("Draft pins prepared. Independent review, exact source closure and actual Windows gate remain required.")
if __name__=="__main__":
    try:main()
    except (ValueError,OSError,KeyError,TypeError):
        print("Draft preparation refused; no release or approval created.",file=sys.stderr);raise SystemExit(1)
