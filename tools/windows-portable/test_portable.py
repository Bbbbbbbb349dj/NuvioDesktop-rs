import copy
import hashlib
from pathlib import Path
import re
import tempfile
import unittest
import zipfile
import portable_pipeline as p

DIGEST="a"*64
PKG="mingw-w64-ucrt-x86_64-mpv"
VER="0.42.0-2"
INVENTORY={"app_sha256":DIGEST,"files":[{"name":"libmpv-2.dll","package":PKG,"version":VER,"sha256":DIGEST}],
           "packages":[{"package":PKG,"version":VER,"binary_archive_sha256":DIGEST,"notice_candidates":[]}],
           "dynamic_roots":[]}
REVIEW={
    "review":{"approved":True,"reviewer":"synthetic-reviewer","scope":"private-development-recipients",
              "corresponding_source_complete":True,"notices_complete":True,"native_dependency_closure_reviewed":True,
              "runtime_loaded_components_reviewed":True,"redistribution_terms_reviewed":True,
              "non_dll_runtime_required":False},
    "inventory":INVENTORY,
    "package_sources":[{"package":PKG,"version":VER,"binary_archive_sha256":DIGEST,
           "source_url":"https://mirror.msys2.org/mingw/sources/mingw-w64-mpv-0.42.0-2.src.tar.zst",
           "recipe_url":"https://github.com/msys2/MINGW-packages/blob/"+("a"*40)+"/mingw-w64-mpv/PKGBUILD",
           "source_matches_binary_reviewed":True,"license_and_build_flags_reviewed":True,
           "source_sha256":DIGEST,"recipe_sha256":DIGEST,"source_components_complete_reviewed":True,
           "supplemental_sources":[]}],
    "project_source":{"git_commit":"b"*40,"matches_executable_reviewed":True,"sha256":DIGEST},
    "project_license_sha256":DIGEST,"notices":{"sha256":DIGEST},"probe_sha256":DIGEST,"fixture_sha256":p.FIXTURE_SHA256,
    "prepare_runtime_sha256":DIGEST,"console_inspector_sha256":DIGEST,
}

class MockValidator:
    DLL_NAME=re.compile(r"[a-z0-9][a-z0-9._+-]{0,122}[.]dll")
    def __init__(self, imports):
        self.imports=imports
    def pe_machine(self,p,dll): return 0x8664
    def windows_inbox_import(self,name): return name=="kernel32.dll"
    def pe_imports(self,p): return self.imports[p.name]
    def validate_windows_imports(self,exe,runtime):
        known={name for name,_ in runtime}
        for item in [exe]+[p for _,p in runtime]:
            assert set(self.pe_imports(item)) <= known | {"kernel32.dll"}

class TestPortable(unittest.TestCase):
    def test_exact_review_and_pins(self):
        self.assertEqual(p.review_approval(REVIEW,INVENTORY),REVIEW["package_sources"])

    def test_deny_missing_review_version_drift_and_bad_sources(self):
        for alter in [
            lambda r:r["review"].update(approved=False),
            lambda r:r["review"].update(runtime_loaded_components_reviewed=False),
            lambda r:r["review"].update(non_dll_runtime_required=True),
            lambda r:r.update(package_sources=[]),
            lambda r:r["package_sources"][0].update(version="0.41.0-6"),
            lambda r:r["package_sources"][0].update(source_url="https://example.invalid/mpv.src.tar.zst"),
            lambda r:r["package_sources"][0].update(recipe_url="https://github.com/msys2/MINGW-packages/blob/main/foo/PKGBUILD"),
            lambda r:r["package_sources"][0].update(source_matches_binary_reviewed=False),
            lambda r:r["package_sources"][0].update(source_components_complete_reviewed=False),
            lambda r:r["project_source"].update(matches_executable_reviewed=False),
        ]:
            with self.subTest(alter=alter), self.assertRaises((ValueError,TypeError)):
                r=copy.deepcopy(REVIEW);alter(r);p.review_approval(r,INVENTORY)

    def test_inventory_drift_denied(self):
        change=copy.deepcopy(INVENTORY)
        change["files"][0]["sha256"]="b"*64
        with self.assertRaises(ValueError):p.review_approval(REVIEW,change)

    def test_extra_dynamic_roots_and_dependencies(self):
        with tempfile.TemporaryDirectory() as d:
            base=Path(d).resolve(); exe=base/"nuvio-gpui.exe"; exe.write_text("test-only")
            imports={"nuvio-gpui.exe":{"kernel32.dll","base.dll"},"libmpv-2.dll":{"base.dll"},
                     "base.dll":set(),"plugin.dll":{"dependency.dll"},"dependency.dll":{"base.dll"}}
            for f in imports:
                if f!=exe.name:(base/f).write_text("test-only")
            mock=MockValidator(imports)
            names=lambda rows:[n for n,_ in rows]
            self.assertEqual(names(p.walk_runtime(exe,base,mock,[])),["base.dll","libmpv-2.dll"])
            self.assertEqual(names(p.walk_runtime(exe,base,mock,["plugin.dll"])),
                             ["base.dll","dependency.dll","libmpv-2.dll","plugin.dll"])
            for roots in [["../plugin.dll"],["plugin.dll","plugin.dll"],["missing.dll"]]:
                with self.assertRaises((ValueError,OSError)):p.walk_runtime(exe,base,mock,roots)

    def test_ucrt_cxx_runtime_basename_is_distinct_from_a_path(self):
        with tempfile.TemporaryDirectory() as d:
            base=Path(d).resolve(); exe=base/"nuvio-gpui.exe"; exe.write_text("test-only")
            imports={exe.name:{"kernel32.dll"},"libmpv-2.dll":{"libstdc++-6.dll"},
                     "libstdc++-6.dll":{"kernel32.dll"}}
            for f in imports:
                if f!=exe.name:(base/f).write_text("test-only")
            mock=MockValidator(imports)
            self.assertEqual([n for n,_ in p.walk_runtime(exe,base,mock,[])],
                             ["libmpv-2.dll","libstdc++-6.dll"])
            for name in ("../libstdc++-6.dll","a/libstdc++-6.dll","wrong:libstdc++-6.dll"):
                self.assertIsNone(mock.DLL_NAME.fullmatch(name))

    def test_synthetic_zip_and_fail_closed_readback(self):
        with tempfile.TemporaryDirectory() as d:
            base=Path(d).resolve(); item=base/"input.txt";item.write_text("synthetic unit test only")
            digest=hashlib.sha256(item.read_bytes()).hexdigest()
            result=base/"unit.zip"
            p.zip_exact(result,[("A.txt",item,digest)])
            with zipfile.ZipFile(result) as z:self.assertEqual(z.read("A.txt"),item.read_bytes())
            with self.assertRaises(ValueError):p.zip_exact(base/"reject.zip",[("../A.txt",item,digest)])
            self.assertFalse((base/"reject.zip").exists())
            with self.assertRaises(ValueError):p.zip_exact(base/"changed.zip",[("A.txt",item,"0"*64)])
            self.assertFalse((base/"changed.zip").exists())

if __name__=="__main__":unittest.main()
