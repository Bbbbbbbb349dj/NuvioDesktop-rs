import copy
import hashlib
from pathlib import Path
import re
import tempfile
import unittest
from unittest.mock import patch, Mock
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
    "codec_fixture_sha256":DIGEST,"compressed_fixture_sha256":"b"*64,
    "test_codec_tools":{
       "approved":True,"test_only_not_redistributed":True,"native_dependency_closure_reviewed":True,
       "runtime_loaded_components_reviewed":True,"isolated_prefix_reviewed":True,
       "source_archives":[{"file":"synthetic-codec-tools.zip","url":"https://example.invalid/tools/version-1.zip",
          "sha256":"c"*64,"official_versioned_origin_reviewed":True,"authenticated_origin_reviewed":True}],
       "files":[{"name":name,"sha256":DIGEST,"source_archive_sha256":"c"*64,
          "matches_authenticated_archive_reviewed":True} for name in ("ffmpeg.exe","ffprobe.exe")],
       "dynamic_roots":[]},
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

    def test_codec_review_refusals(self):
        for alter in [
            lambda r:r.pop("codec_fixture_sha256"),
            lambda r:r.update(compressed_fixture_sha256=None),
            lambda r:r.update(compressed_fixture_sha256="bad"),
            lambda r:r["test_codec_tools"].update(test_only_not_redistributed=False),
            lambda r:r["test_codec_tools"]["source_archives"][0].update(authenticated_origin_reviewed=False),
            lambda r:r["test_codec_tools"]["files"][0].update(matches_authenticated_archive_reviewed=False),
            lambda r:r["test_codec_tools"]["files"][0].update(source_archive_sha256="d"*64),
            lambda r:r["test_codec_tools"]["files"][1].update(name="ffmpeg.exe"),
            lambda r:r["test_codec_tools"].update(dynamic_roots=["not-in-reviewed-prefix.dll"]),
            lambda r:r["test_codec_tools"]["files"][1].update(name="../ffprobe.exe"),
        ]:
            with self.subTest(alter=alter), self.assertRaises((ValueError,TypeError,KeyError)):
                r=copy.deepcopy(REVIEW);alter(r);p.review_approval(r,INVENTORY)

    def test_optional_prior_movie_pin(self):
        r=copy.deepcopy(REVIEW);r.pop("compressed_fixture_sha256")
        self.assertEqual(p.review_approval(r,INVENTORY),r["package_sources"])

    def test_compressed_pair_binds_exact_bytes_and_refuses_drift(self):
        for differing_bytes, differing_report, wrong_pin in (
                (False,False,False),(True,False,False),
                (False,True,False),(False,False,True)):
            with self.subTest(differing_bytes=differing_bytes,differing_report=differing_report,wrong_pin=wrong_pin), tempfile.TemporaryDirectory() as d:
                base=Path(d).resolve(); fixture=base/"source.avi"; out=base/"movie.mp4"
                p.replay.generate(fixture)
                calls=[]
                good=hashlib.sha256(b"synthetic").hexdigest()
                def generate(tools, avi, dest):
                    calls.append(dest)
                    dest.write_bytes(b"drift" if len(calls)==2 and differing_bytes else b"synthetic")
                    return {"sha256":good, "marker": "drift" if len(calls)==2 and differing_report else "verified"}
                with patch.object(p.codec,"generate",side_effect=generate):
                    if differing_bytes or differing_report or wrong_pin:
                        with self.assertRaises(ValueError):
                            p.verified_compressed_pair(Mock(),fixture,out,"b"*64 if wrong_pin else None)
                    else:
                        report, observed=p.verified_compressed_pair(Mock(),fixture,out,good)
                        self.assertEqual(observed,good)
                        self.assertEqual(report["sha256"],good)
                        self.assertEqual(list(base.glob("*.mp4")),[out])
                self.assertEqual(len(set(calls)),2)

    def test_exact_codec_dll_closure_refuses_extras_or_missing(self):
        with tempfile.TemporaryDirectory() as d:
            base=Path(d).resolve()
            data=b"synthetic tool component"
            h=hashlib.sha256(data).hexdigest()
            names={n:h for n in ("ffmpeg.exe","ffprobe.exe","codec.dll","helper.dll")}
            for n in names:(base/n).write_bytes(data)
            imports={"ffmpeg.exe":{"kernel32.dll","codec.dll"},"ffprobe.exe":{"codec.dll"},
                     "codec.dll":{"helper.dll"},"helper.dll":set()}
            v=MockValidator(imports)
            p.codec_dependency_check(base,names,v,[])
            (base/"unlisted.dll").write_bytes(data)
            with self.assertRaises(ValueError):p.codec_dependency_check(base,names,v,[])
            (base/"unlisted.dll").unlink()
            (base/"codec.dll").write_bytes(b"changed")
            with self.assertRaises(ValueError):p.codec_dependency_check(base,names,v,[])
            (base/"codec.dll").write_bytes(data)
            imports["codec.dll"]={"unprovided.dll"}
            with self.assertRaises(ValueError):p.codec_dependency_check(base,names,v,[])
            imports["codec.dll"]=set()
            with self.assertRaises(ValueError):p.codec_dependency_check(base,names,v,[])
            p.codec_dependency_check(base,names,v,["helper.dll"])

    def test_three_probe_modes_and_media_before_zip(self):
        # Scoped source-contract check, not PowerShell syntax or execution proof.
        probe=Path(__file__).with_name("verify-portable-windows.ps1").read_text()
        self.assertIn("foreach ($launchMode in @('no-argument','raw-avi','h264-aac-mp4'))",probe)
        self.assertIn("$startInfo.ArgumentList.Add($currentMedia.FullName)",probe)
        self.assertGreaterEqual(probe.count("Assert-VerifiedMedia"),4)
        self.assertIn("$changes -lt 3",probe)
        self.assertIn("$child.CloseMainWindow()",probe)
        self.assertIn("PATH=($system32 + ';' + $windows)",probe)
        source=Path(p.__file__).read_text()
        self.assertLess(source.index("media_evidence, compressed_sha = verified_compressed_pair"),source.index('zip_exact(output/"NuvioGPUI-Windows-x64-core-only.zip"'))
        self.assertIn('"-CompressedMedia",str(compressed),"-CompressedMediaSha256",compressed_sha',source)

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
