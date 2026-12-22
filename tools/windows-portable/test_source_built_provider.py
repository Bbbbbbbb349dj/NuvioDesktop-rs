"""Actual synthetic ZIP and canonical AVI/MP4 replay; real generated PE tables, native Windows mocked."""
from contextlib import ExitStack
import copy
import json
from pathlib import Path
import shutil
import struct
import unittest
from unittest.mock import patch
from types import SimpleNamespace
import zipfile

import portable_pipeline as p
import source_built_provider as b
import source_built_privacy as privacy
import test_stored_fixture as stored
import test_provider_assembly as pa
from preflight import pe_preflight as pe

def synthetic_pe(dll,normal,delay=()):
    # Header/table data only; no executable code, no copied binary.
    b=bytearray(0xa00);b[:2]=b'MZ';struct.pack_into('<I',b,0x3c,0x80);b[0x80:0x84]=b'PE\0\0'
    struct.pack_into('<HHIIIHH',b,0x84,0x8664,1,0,0,0,0xf0,0x2000 if dll else 2)
    opt=0x98;struct.pack_into('<H',b,opt,0x20b);struct.pack_into('<Q',b,opt+24,0x140000000)
    struct.pack_into('<I',b,opt+60,0x200);struct.pack_into('<I',b,opt+108,16)
    struct.pack_into('<II',b,opt+112+8,0x1000,20*(len(normal)+1))
    struct.pack_into('<II',b,opt+112+13*8,0x1100,32*(len(delay)+1))
    b[opt+0xf0:opt+0xf0+6]=b'.rdata'
    struct.pack_into('<IIII',b,opt+0xf0+8,0x800,0x1000,0x800,0x200)
    for i,name in enumerate(normal):
        n=0x400+i*64;raw=name.encode('ascii')+b'\0';b[n:n+len(raw)]=raw
        struct.pack_into('<5I',b,0x200+i*20,0,0,0,n-0x200+0x1000,0)
    for i,name in enumerate(delay):
        n=0x600+i*64;raw=name.encode('ascii')+b'\0';b[n:n+len(raw)]=raw
        struct.pack_into('<8I',b,0x300+i*32,1,n-0x200+0x1000,0,0,0,0,0,0)
    return bytes(b)

class Validator(pa.Validator):
    imports={
        "nuvio-gpui.exe":{"kernel32.dll"},
        "libmpv-2.dll":{"kernel32.dll","avcodec-62.dll"},
        "avcodec-62.dll":{"kernel32.dll","libwinpthread-1.dll"},
        "libwinpthread-1.dll":{"kernel32.dll"},
        "dynamic-codec.dll":{"kernel32.dll"},
        "no-console.exe":{"kernel32.dll"},
    }
    def pe_machine(self,path,dll):
        raw=path.read_bytes()
        if raw==b"bad machine":return 0x14c
        off=struct.unpack_from("<I",raw,0x3c)[0]
        if bool(struct.unpack_from("<H",raw,off+22)[0]&0x2000)!=dll:raise ValueError("wrong test PE type")
        return struct.unpack_from("<H",raw,off+4)[0]
    def pe_imports(self,path):
        raw=bytearray(path.read_bytes());off=struct.unpack_from("<I",raw,0x3c)[0]
        # Independent parser is DLL-only; executable test data differs only in type.
        struct.pack_into("<H",raw,off+22,0x2000)
        table=pe.PE(raw)
        return set(table.imports())|set(table.imports(True))
    def validate_windows_imports(self,exe,runtime):
        names={n for n,_ in runtime}
        for path in [exe]+[path for _,path in runtime]:
            assert self.pe_imports(path)<=(names|{"kernel32.dll"})

def entry(path):
    return {"file":path.name,"sha256":p.a.sha(path),"bytes":path.stat().st_size}

class Tests(unittest.TestCase):
    def setup_case(self):
        st=stored.StoredTests();assembly,c=st.setup_case(False)
        self.addCleanup(st.doCleanups)
        # Replace only the selected provider. Existing real shared fixture, ZIP,
        # exact replay, review, and post-probe checks remain in production path.
        c.args.isolated_msys_root=None
        c.args.binary.write_bytes(synthetic_pe(False,["kernel32.dll"]))
        c.args.binary_sha256=p.a.sha(c.args.binary)
        c.args.console_inspector.write_bytes(synthetic_pe(False,["kernel32.dll"]))
        c.review["console_inspector_sha256"]=p.a.sha(c.args.console_inspector)
        root=c.scratch/'source-built';runtime=root/'runtime';runtime.mkdir(parents=True)
        c.args.source_built_root=root
        helper=c.dirs/'source_built_provider.py';shutil.copyfile(b.__file__,helper)
        c.args.provider_review=root/'provider-review.json'
        src=c.f.src
        def file(name,content):
            path=src/name;path.write_bytes(content);return entry(path)
        private=[{"role":r,"input":file(r+".txt",("synthetic private "+r).encode())} for r in sorted(b.EVIDENCE)]
        components=[]
        dlls=[]
        for ident,version,name in [("mpv","0.42.0","libmpv-2.dll"),("ffmpeg","8.1.4","avcodec-62.dll"),
                                    ("winpthreads","12.0.0","libwinpthread-1.dll"),("dynamic","1.0","dynamic-codec.dll")]:
            files=[{"role":role,"input":file(ident+"-"+role+".txt",(ident+role).encode())}
                   for role in ("source","recipe","license")]
            comp={"id":ident,"version":version,"source_sha256":files[0]["input"]["sha256"],
                  "build_recipe_sha256":files[1]["input"]["sha256"],"source_origin":f"https://example.invalid/{ident}/{version}/source.tar",
                  "files":files}
            components.append(comp)
            dll=runtime/name
            # avcodec imports its compiler runtime through a genuine delay table.
            dll.write_bytes(synthetic_pe(True,["kernel32.dll"],sorted(Validator.imports[name]-{"kernel32.dll"})))
            dlls.append({"name":name,"bytes":dll.stat().st_size,"sha256":p.a.sha(dll),
                         "component":ident,"version":version,"source_sha256":comp["source_sha256"],
                         "build_recipe_sha256":comp["build_recipe_sha256"],"linked_components":[],
                         "imports":sorted(Validator.imports[name])})
        c.manifest={"schema":1,"provider":b.PROVIDER,"target":"x86_64-w64-mingw32ucrt",
                    "build_flags":{k:True for k in b.FLAGS},
                    "toolchain":{"target":"x86_64-w64-mingw32ucrt","compiler":"gcc-ucrt","version":"14.2.0",
                                 "source_receipt":file("tool-source.json",b"synthetic source verification"),
                                 "config_receipt":file("tool-config.json",b"synthetic configuration verification")},
                    "dlls":dlls,"components":components,"dynamic_roots":["dynamic-codec.dll"]}
        c.config={"schema":1,"target":c.manifest["target"],"compiler":"gcc-ucrt","version":"14.2.0",
                  "compiler_sha256":"e"*64,"build_flags":copy.deepcopy(c.manifest["build_flags"]),
                  "components":[{k:comp[k] for k in ("id","version","source_sha256","build_recipe_sha256")}
                                | {"configure_argv":["synthetic-configure","--target=x86_64-w64-mingw32ucrt"],
                                   "build_argv":["synthetic-build","-j2"],"output_sha256":{row["name"]:row["sha256"]}}
                                for comp,row in zip(components,dlls)]}
        c.provider={"provider":b.PROVIDER,"project_commit":"f"*40,"app_sha256":c.args.binary_sha256,
                    "private_evidence":private,"manifest_sha256":"",
                    "review":dict(scope="private-development-recipients",non_dll_runtime_required=False,reviewer="synthetic test",
                                  **{k:True for k in ("approved","complete_corresponding_source_reviewed","exact_binary_build_reviewed",
                                     "redistribution_terms_reviewed","notices_complete_reviewed","runtime_dynamic_roots_complete_reviewed",
                                     "source_origins_and_authentication_reviewed","security_applicability_reviewed",
                                     "software_only_scope_reviewed","libmpv_abi_2_reviewed","runtime_privacy_receipt_reviewed")})}
        c.review.pop("package_sources")
        c.review.update(provider=b.PROVIDER,source_built_provider_sha256=p.a.sha(helper))
        c.root=root;c.runtime_dir=runtime;c.assembly=assembly;c.st=st
        self.sync(c)
        return c
    def sync(self,c):
        config=c.f.src/"tool-config.json";config.write_text(json.dumps(c.config))
        c.manifest["toolchain"]["config_receipt"]=entry(config)
        manifest=c.root/"runtime-build.json";manifest.write_text(json.dumps(c.manifest))
        c.provider["manifest_sha256"]=p.a.sha(manifest)
        privacy_path=c.root/privacy.RECEIPT_NAME
        try:
            # Only synthetic inert PE contents and fake private roots. The actual
            # emitter scans these exact fixture bytes, not a forged clean result.
            receipt=privacy.create_receipt(manifest,c.provider["manifest_sha256"],c.runtime_dir,
                                           ["/synthetic/private-builder"])
            privacy_path.write_bytes(privacy.encoded(receipt))
        except (ValueError,OSError):
            # Existing negative cases intentionally alter or remove runtime inputs.
            # Keep their prior receipt stale, never manufacture an approving one.
            if not privacy_path.exists():raise
        c.provider["privacy_receipt_sha256"]=p.a.sha(privacy_path)
        c.args.provider_review.write_text(json.dumps(c.provider))
        c.args.provider_review_sha256=p.a.sha(c.args.provider_review)
        c.review["provider_review_sha256"]=c.args.provider_review_sha256
        c.review["inventory"]={"app_sha256":c.args.binary_sha256,
                               "files":sorted(c.manifest["dlls"],key=lambda r:r["name"]),
                               "dynamic_roots":c.manifest["dynamic_roots"]}
        c.args.review.write_text(json.dumps(c.review));c.args.review_sha256=p.a.sha(c.args.review)
    def run_case(self,c,mutate=None,replay_fail=False):
        with patch.dict("os.environ",{"GITHUB_EVENT_NAME":"workflow_dispatch","GITHUB_REF":"refs/heads/main"}),patch.object(b,"__file__",str(c.dirs/'source_built_provider.py')),patch.object(pa,"Validator",Validator):
            with patch.object(p.pack,'__file__',str(c.dirs/'portable_fixture_pack.py')),patch.object(p.stored,'__file__',str(c.dirs/'stored_codec_fixture.py')),patch.object(p,'verified_codec_tools',side_effect=AssertionError("unexpected codec tool use")):
                return c.assembly.run_case(c,mutate,replay_fail)
    def test_actual_delay_import_parser(self):
        c=self.setup_case();dll=c.runtime_dir/"avcodec-62.dll";table=pe.PE(dll.read_bytes())
        self.assertEqual(table.imports(),["kernel32.dll"])
        self.assertEqual(table.imports(True),["libwinpthread-1.dll"])
        self.assertEqual(Validator().pe_imports(dll),{"kernel32.dll","libwinpthread-1.dll"})

    def test_exact_assembly_uses_real_two_media_fixture_and_shared_probe(self):
        c=self.setup_case();self.assertEqual(self.run_case(c),0)
        output=c.args.output
        with zipfile.ZipFile(output/'NuvioGPUI-Windows-x64-core-only.zip') as z:
            m=json.loads(z.read('SOURCE-AND-RUNTIME-MANIFEST.json'))
            self.assertEqual(m["package_scope"],"core-only")
            self.assertEqual(m["synthetic_compressed_mp4_sha256"],p.pack.MP4_SHA)
            self.assertEqual(m["source_built_provider"]["feature_scope"],"software-only-core-development")
            self.assertEqual(m["source_built_provider"]["runtime_privacy"]["receipt_sha256"],
                             c.provider["privacy_receipt_sha256"])
            self.assertNotIn(privacy.RECEIPT_NAME,z.namelist())
            self.assertEqual({r["filename"] if "filename" in r else r["name"] for r in m["inventory"]["files"]},set(Validator.imports)-{"no-console.exe","nuvio-gpui.exe"})
            self.assertIn("libwinpthread-1.dll",z.namelist());self.assertNotIn("rights-review.txt",z.namelist())
        with zipfile.ZipFile(output/'NuvioGPUI-CorrespondingSource-core-only.zip') as z:
            self.assertIn("source-built/winpthreads/winpthreads-source.txt",z.namelist())
            self.assertTrue(all('rights-review' not in n and 'tool-config' not in n and
                                privacy.RECEIPT_NAME not in n for n in z.namelist()))
    def test_reviewed_input_failures_before_release(self):
        for fault in ("missing-dll","extra-dll","bad-pe","unmapped-component","source-hash","recipe-hash","rights",
                      "review-scope","dynamic-root","missing-import","observed-import-drift","source-file","wrong-flags","private-alias","config-output","config-argv","config-toolchain"):
            with self.subTest(fault=fault):
                c=self.setup_case();r=c.manifest["dlls"][0]
                if fault=="missing-dll":(c.runtime_dir/"libwinpthread-1.dll").unlink()
                elif fault=="extra-dll":(c.runtime_dir/"extra.dll").write_bytes(b"unknown")
                elif fault=="bad-pe":
                    path=c.runtime_dir/r["name"];path.write_bytes(b"bad machine");r.update(bytes=path.stat().st_size,sha256=p.a.sha(path))
                elif fault=="unmapped-component":r["component"]="missing"
                elif fault=="source-hash":r["source_sha256"]="1"*64
                elif fault=="recipe-hash":r["build_recipe_sha256"]="1"*64
                elif fault=="rights":c.provider["private_evidence"].pop()
                elif fault=="review-scope":c.provider["review"]["scope"]="unreviewed"
                elif fault=="dynamic-root":c.manifest["dynamic_roots"]=[]
                elif fault=="missing-import":
                    c.manifest["dlls"].pop(2);c.manifest["components"].pop(2);(c.runtime_dir/"libwinpthread-1.dll").unlink()
                elif fault=="observed-import-drift":r["imports"]=["kernel32.dll"]
                elif fault=="source-file":(c.f.src/"mpv-source.txt").unlink()
                elif fault=="wrong-flags":c.manifest["build_flags"]["software_render_api"]=False
                elif fault=="config-output":c.config["components"][0]["output_sha256"]["libmpv-2.dll"]="a"*64
                elif fault=="config-argv":c.config["components"][0]["configure_argv"]=[]
                elif fault=="config-toolchain":c.config["compiler"]="other"
                elif fault=="private-alias":c.review["notices"].update(c.provider["private_evidence"][-1]["input"])
                self.sync(c)
                with self.assertRaises((ValueError,OSError)):self.run_case(c)
                self.assertFalse(c.args.output.exists())
    def test_privacy_review_and_exact_bound_receipt_required(self):
        for fault in ("missing","review-incomplete","receipt-pin","manifest-binding","tool","coverage","hit"):
            with self.subTest(fault=fault):
                c=self.setup_case()
                receipt=c.root/privacy.RECEIPT_NAME
                if fault=="missing":
                    receipt.unlink()
                elif fault=="review-incomplete":
                    c.provider["review"]["runtime_privacy_receipt_reviewed"]=False
                elif fault=="receipt-pin":
                    c.provider["privacy_receipt_sha256"]="0"*64
                else:
                    doc=json.loads(receipt.read_text())
                    if fault=="manifest-binding":doc["manifest_sha256"]="0"*64
                    elif fault=="tool":doc["tool"]["scanner_sha256"]="0"*64
                    elif fault=="coverage":doc["files"].pop()
                    elif fault=="hit":doc["files"][0]["counts"]["ascii_or_utf8"]["rdata"]=1
                    receipt.write_bytes(privacy.encoded(doc))
                    # Even a repinned malformed receipt cannot bypass validation.
                    c.provider["privacy_receipt_sha256"]=p.a.sha(receipt)
                c.args.provider_review.write_text(json.dumps(c.provider))
                c.args.provider_review_sha256=p.a.sha(c.args.provider_review)
                c.review["provider_review_sha256"]=c.args.provider_review_sha256
                c.args.review.write_text(json.dumps(c.review));c.args.review_sha256=p.a.sha(c.args.review)
                with self.assertRaises((ValueError,OSError)):self.run_case(c)
                self.assertFalse(c.args.output.exists())

    def test_post_replay_mutation_and_failed_native_gate(self):
        for name in ("runtime-build.json","provider-review.json",privacy.RECEIPT_NAME,"runtime/avcodec-62.dll","private","source"):
            with self.subTest(name=name):
                c=self.setup_case()
                def mutate(c):
                    path=c.f.src/("rights-review.txt" if name=="private" else "mpv-source.txt") if name in {"private","source"} else c.root/name
                    with path.open("ab") as out:out.write(b"drift")
                with self.assertRaises((ValueError,OSError)):self.run_case(c,mutate)
                self.assertFalse(c.args.output.exists())
        c=self.setup_case()
        with self.assertRaisesRegex(ValueError,"clean-replay-failed"):self.run_case(c,replay_fail=True)
        self.assertFalse(c.args.output.exists())

if __name__=="__main__":unittest.main()
