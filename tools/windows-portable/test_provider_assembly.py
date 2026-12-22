"""Exercise the shared real ZIP build/extraction with synthetic inputs only.
Native probe, synthetic compressed encoder and platform PE/package trust calls
are mocks; no external executables, actual archives, or Windows behavior claims.
"""
import copy
from contextlib import ExitStack
import hashlib
import json
from pathlib import Path
import shutil
from types import SimpleNamespace
import tempfile
import unittest
from unittest.mock import patch, Mock
import zipfile
import portable_pipeline as p
import test_portable as baseline
import test_static_provider as fixture


def write(path,data):
    path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(data);return path

class FakeMsys:
    def __init__(self,root):
        self.base=root;self.runtime=root/'ucrt64/bin';self.archive_file=write(root/'invented.pkg.tar.zst',b'fictional signed package data')
        self.dll=write(self.runtime/'libmpv-2.dll',b'fictional runtime')
    def owner(self,path):return baseline.PKG
    def package(self,owner):return baseline.VER,['/ucrt64/bin/libmpv-2.dll']
    def archive(self,owner,version):return self.archive_file
    def posix(self,path):return '/'+path.relative_to(self.base).as_posix()
    def bytes_match(self,path,member,archive):return p.a.sha(path)

class Validator(fixture.Validator):
    DLL_NAME=baseline.MockValidator.DLL_NAME
    def validate_windows_imports(self,exe,runtime):
        self_calls=getattr(self,'calls',[]);self_calls.append((exe.name,[name for name,_ in runtime]));self.calls=self_calls

class Assembly(unittest.TestCase):
    def setup_case(self,is_static):
        f=fixture.StaticProviderTests();f.setUp();self.addCleanup(f.doCleanups)
        scratch=f.root;workspace=scratch/'checkout';workspace.mkdir()
        dirs=workspace/'tools/windows-portable';dirs.mkdir(parents=True)
        for path in (p.replay.__file__,p.codec.__file__,p.static.__file__):shutil.copyfile(path,dirs/Path(path).name)
        probe=write(dirs/'verify-portable-windows.ps1',b'fake native probe not executed')
        package_script=write(workspace/'apps/desktop-gpui/tools/package-native/package.py',b'fake validator not executed')
        inspector=write(scratch/'no-console.exe',b'fake inspector not executed')
        license=write(workspace/'LICENSE',b'fictional license')
        project=write(f.src/'project.tar',b'fictional project source')
        notices=write(f.src/'notices.txt',b'fictional reviewed runtime notices')
        review=copy.deepcopy(baseline.REVIEW);review['package_scope']='core-only';review['project_source'].update(file=project.name,sha256=p.a.sha(project),git_commit='f'*40)
        review['notices'].update(file=notices.name,sha256=p.a.sha(notices));review['project_license_sha256']=p.a.sha(license)
        for key,path in [('probe_sha256',probe),('console_inspector_sha256',inspector),('prepare_runtime_sha256',dirs/'prepare_runtime.py'),('codec_fixture_sha256',dirs/'codec_fixture.py')]:review[key]=p.a.sha(path)
        media=b'fictional compressed movie; not a valid codec test'
        review.pop('compressed_fixture_sha256',None)
        codec_root=scratch/'codec';codec_root.mkdir();provenance=scratch/'codec-provenance';provenance.mkdir()
        codec_archive=write(provenance/'synthetic-codec-tools.zip',b'fictional codec archive')
        review['test_codec_tools']['source_archives'][0]['sha256']=p.a.sha(codec_archive)
        for row in review['test_codec_tools']['files']:
            item=write(codec_root/row['name'],b'fictional executable')
            row['sha256']=p.a.sha(item);row['source_archive_sha256']=p.a.sha(codec_archive)
        runtime=None;provider_review=None;archive=None;provider_sha=None
        if is_static:
            provider_root=scratch/'provider';provider_root.mkdir();archive=f.archive.rename(provider_root/f.archive.name)
            provider_review=provider_root/'provider-review.json';provider_review.write_text(json.dumps(f.r));provider_sha=p.a.sha(provider_review)
            review.pop('package_sources');review.update(provider=p.static.PROVIDER,provider_review_sha256=provider_sha,static_provider_sha256=p.a.sha(dirs/'static_provider.py'))
            review['inventory']={'app_sha256':p.a.sha(f.exe),'files':[{'name':'libmpv-2.dll','sha256':fixture.h(f.data['libmpv-2.dll'])}],'dynamic_roots':[]}
        else:
            runtime=FakeMsys(scratch/'msys')
            review['inventory']=p.inventory(f.exe,Validator(),runtime,[])
            row=review['package_sources'][0];row['binary_archive_sha256']=p.a.sha(runtime.archive_file)
            for k,name in [('source','source.tar'),('recipe','PKGBUILD')]:
                file=write(f.src/name,('fictional '+k).encode());row[k+'_file']=file.name;row[k+'_sha256']=p.a.sha(file)
        review_path=scratch/'common-review.json';review_path.write_text(json.dumps(review))
        args=SimpleNamespace(binary=f.exe,isolated_msys_root=runtime.base if runtime else None,static_release_archive=archive,
            provider_review=provider_review,provider_review_sha256=provider_sha,binary_sha256=p.a.sha(f.exe),package_script=package_script,
            package_script_sha256=p.a.sha(package_script),probe=probe,console_inspector=inspector,review=review_path,review_sha256=p.a.sha(review_path),source_dir=f.src,
            codec_tool_prefix=codec_root,codec_provenance_dir=provenance,dynamic_root=[],scope='core-only',output=scratch/'nuvio-portable-core-only-reviewed')
        return SimpleNamespace(f=f,args=args,workspace=workspace,scratch=scratch,runtime=runtime,review=review,media=media,dirs=dirs)
    def run_case(self,c,mutate=None,replay_fail=False):
        def generate(tools,avi,dest):
            dest.write_bytes(c.media)
            return {'sha256':fixture.h(c.media),'container':'fictional','duration_seconds':60,'video':'fixture','audio':'fixture','decoded_frames':0,'decoded_stereo_pcm':False}
        def mock_probe(cmd,**kwargs):
            # Probe is deliberately mocked only at subprocess boundary, but verify exact real extracted ZIP files.
            args=c.args;exe=Path(cmd[cmd.index('-Executable')+1]);media=Path(cmd[cmd.index('-Media')+1]);mp4=Path(cmd[cmd.index('-CompressedMedia')+1]);manifest=Path(cmd[cmd.index('-RuntimeManifest')+1])
            self.assertEqual(p.a.sha(exe),args.binary_sha256);self.assertEqual(p.a.sha(media),p.FIXTURE_SHA256)
            self.assertEqual(p.a.sha(mp4),fixture.h(c.media));self.assertEqual(manifest.parent,exe.parent)
            self.assertEqual(manifest.parent.name,'replayed-archive');self.assertFalse(args.output.exists())
            self.assertTrue((exe.parent/'libmpv-2.dll').is_file())
            if mutate:mutate(c)
            return SimpleNamespace(returncode=1 if replay_fail else 0)
        with ExitStack() as stack:
            stack.enter_context(patch.dict('os.environ',{'GITHUB_SHA':'f'*40}))
            stack.enter_context(patch.object(p,'guard',return_value=(c.scratch,c.workspace)))
            stack.enter_context(patch.object(p,'default_mpv_absent'))
            stack.enter_context(patch.object(p.a,'load_validator',return_value=Validator()))
            stack.enter_context(patch.object(p,'IsolatedMsys',return_value=c.runtime))
            stack.enter_context(patch.object(p.replay,'__file__',str(c.dirs/'prepare_runtime.py')))
            stack.enter_context(patch.object(p.codec,'__file__',str(c.dirs/'codec_fixture.py')))
            stack.enter_context(patch.object(p.static,'__file__',str(c.dirs/'static_provider.py')))
            # Use real fixture-dependent codec provenance + closure checks; only actual execution mocked.
            stack.enter_context(patch.object(p.codec,'Tools',return_value=Mock()))
            stack.enter_context(patch.object(p.codec,'generate',side_effect=generate))
            stack.enter_context(patch.object(p,'native_powershell',return_value=Path('mock-pwsh')))
            stack.enter_context(patch.object(p.subprocess,'run',side_effect=mock_probe))
            if c.args.static_release_archive:
                def prepare_synthetic(exe,archive,review,review_sha,source,stage,validator,commit):
                    # Production exact pin remains intact; internal injection only for invented unit archives.
                    return p.static._prepare(exe,archive,review,review_sha,source,stage,validator,c.f.pin,c.f.build,commit)
                stack.enter_context(patch.object(p.static,'prepare',side_effect=prepare_synthetic))
            return p.run_pipeline(c.args,stack)
    def test_both_providers_shared_exact_zip_assembly(self):
        for static in (False,True):
            with self.subTest(static=static):
                c=self.setup_case(static);self.assertEqual(self.run_case(c),0)
                with zipfile.ZipFile(c.args.output/'NuvioGPUI-Windows-x64-core-only.zip') as archive:
                    manifest=json.loads(archive.read('SOURCE-AND-RUNTIME-MANIFEST.json'))
                    self.assertIn('static_provider' if static else 'package_sources',manifest)
                    self.assertEqual(manifest['package_scope'],'core-only');self.assertEqual(manifest['engine_readiness']['torrent'],'not-included-not-native-verified');self.assertEqual(manifest['engine_readiness']['usenet'],'not-included-not-native-verified')
                    self.assertEqual(set(archive.namelist()),{'nuvio-gpui.exe','libmpv-2.dll','LICENSE.txt','RuntimeNotices.txt','runtime-files.json','SOURCE-AND-RUNTIME-MANIFEST.json'})
                with zipfile.ZipFile(c.args.output/'NuvioGPUI-CorrespondingSource-core-only.zip') as source:
                    self.assertTrue(any(n.startswith('provider/' if static else 'packages/') for n in source.namelist()))
                    self.assertIn('project/project.tar',source.namelist());self.assertNotIn('private_review_evidence',source.namelist())
    def test_provider_and_source_drift_after_native_gate_fail_closed(self):
        for static in (False,True):
            for change in ('provider','source','review'):
                with self.subTest(static=static,change=change):
                    c=self.setup_case(static)
                    def mutate(c):
                        target={'provider':c.args.static_release_archive if static else c.runtime.dll,
                                'source':c.f.src/'project.tar','review':c.args.provider_review if static else c.args.review}[change]
                        with target.open('ab') as out:out.write(b'drift')
                    with self.assertRaises(ValueError):self.run_case(c,mutate)
                    self.assertFalse(c.args.output.exists())
    def test_static_review_mismatch_and_missing_source_never_release(self):
        for change in ('review','source','private-alias','dynamic-root'):
            with self.subTest(change=change):
                c=self.setup_case(True)
                if change=='review':c.review['provider_review_sha256']='a'*64;c.args.review.write_text(json.dumps(c.review));c.args.review_sha256=p.a.sha(c.args.review)
                elif change=='source':(c.f.src/'ffmpeg-source.txt').unlink()
                elif change=='private-alias':
                    private=c.f.src/'rights-review.txt';c.review['notices'].update(file=private.name,sha256=p.a.sha(private));c.args.review.write_text(json.dumps(c.review));c.args.review_sha256=p.a.sha(c.args.review)
                else:c.args.dynamic_root=['extra.dll']
                with self.assertRaises((ValueError,OSError)):self.run_case(c)
                self.assertFalse(c.args.output.exists())
    def test_missing_full_engine_gate_and_core_review_mismatch_never_release(self):
        for scope in (None,'engine-complete','core-only'):
            with self.subTest(scope=scope):
                c=self.setup_case(True);c.args.scope=scope
                if scope=='core-only':
                    c.review['package_scope']='engine-complete';c.args.review.write_text(json.dumps(c.review));c.args.review_sha256=p.a.sha(c.args.review)
                with self.assertRaises(ValueError):self.run_case(c)
                self.assertFalse(c.args.output.exists())
    def test_failed_probe_never_release_for_either_provider(self):
        for static in (False,True):
            with self.subTest(static=static):
                c=self.setup_case(static)
                with self.assertRaisesRegex(ValueError,'clean-replay-failed'):self.run_case(c,replay_fail=True)
                self.assertFalse(c.args.output.exists())

if __name__=='__main__':unittest.main()
