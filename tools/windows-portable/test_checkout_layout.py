"""Original-tools-only checkout contract; no native execution or remote Git access."""
from pathlib import Path
import hashlib
import shutil
import subprocess
import tempfile
import unittest
import portable_fixture_pack as pack
import portable_pipeline as pipeline
import sidecar_contract as sidecars

ROOT=Path(__file__).resolve().parent
PINNED=("portable_fixture_pack.py","stored_codec_fixture.py","prepare_runtime.py","codec_fixture.py",
        "fixtures/portable-generated.mp4","fixtures/portable-generated.receipt.json",
        "sidecar_contract.py","sidecars/prepare.py","sidecars/usenet-notice-pins.json","verify-portable-windows.ps1")

def sha(file):return hashlib.sha256(file.read_bytes()).hexdigest()

class CheckoutTests(unittest.TestCase):
    def test_canonical_paths_no_duplicate_sidecar_helper(self):
        self.assertEqual(Path(sidecars.sc.__file__).resolve(),ROOT/'sidecars/prepare.py')
        self.assertFalse((ROOT/'sidecar_prepare.py').exists())
        self.assertFalse((ROOT/'usenet-notice-pins.json').exists())
        self.assertEqual(pack.canonical_inputs()[0],ROOT/'fixtures'/pack.stored.ASSET)
        self.assertTrue(all(b'\r\n' not in (ROOT/path).read_bytes() for path in PINNED if not path.endswith('.mp4')))
    @unittest.skipUnless(shutil.which('git'),'local Git required for synthetic checkout test')
    def test_autocrlf_true_round_trip_preserves_review_hashes(self):
        # Never inspect/clone the user's repo; create an empty local synthetic
        # repo containing only our own original reviewed fixture/helper files.
        with tempfile.TemporaryDirectory() as name:
            base=Path(name).resolve();repo=base/'minimal';repo.mkdir();prefix=repo/'tools/windows-portable';prefix.mkdir(parents=True)
            for path in ('.gitattributes',*PINNED):
                target=prefix/path;target.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(ROOT/path,target)
            def git(*args):
                result=subprocess.run(['git','-C',str(repo),'-c','core.autocrlf=true',*args],capture_output=True,check=True,timeout=30)
                return result.stdout
            git('init','-q');git('add','--','tools/windows-portable')
            checkout=base/'replayed';checkout.mkdir()
            git('checkout-index','--all','--force','--prefix='+checkout.as_posix()+'/')
            for path in PINNED:
                self.assertEqual(sha(checkout/'tools/windows-portable'/path),sha(ROOT/path),path)
            attrs=git('check-attr','text','eol','filter','working-tree-encoding','--','tools/windows-portable/fixtures/portable-generated.mp4').decode()
            self.assertIn('text: unset',attrs);self.assertIn('filter: unset',attrs)
    def test_native_gate_source_contract_not_runtime_claim(self):
        probe=(ROOT/'verify-portable-windows.ps1').read_text()
        self.assertEqual(sha(ROOT/'verify-portable-windows.ps1'),'cee924f8cd01dc8d4686d3e37949d264ee0d8b3aa27df9b6839f3eaf0deb7a04')
        for required in ("foreach ($launchMode in @('no-argument','raw-avi','h264-aac-mp4'))",
                         '$startInfo.Environment.Clear()', 'PATH=($system32 + \';\' + $windows)',
                         '$startInfo.WorkingDirectory = $bin.DirectoryName', '$startInfo.ArgumentList.Add($currentMedia.FullName)',
                         '$changes -lt 3','Confirm-PortableModules $child $true','$child.CloseMainWindow()'):
            self.assertIn(required,probe)
        source=Path(pipeline.__file__).read_text()
        self.assertLess(source.index('pack.verified_fixture_pair(work)'),source.index('zip_exact(output/"NuvioGPUI-Windows-x64-core-only.zip"'))
        self.assertIn('"-CompressedMedia",str(compressed),"-CompressedMediaSha256",compressed_sha',source)
        self.assertIn('run.returncode == 0',source)
        self.assertLess(source.index('provider.recheck()\n        require(all(a.sha(item)'),source.index('output.rename(dest)'))

if __name__=='__main__':unittest.main()
