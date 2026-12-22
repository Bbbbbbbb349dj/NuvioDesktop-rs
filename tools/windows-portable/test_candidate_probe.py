"""Synthetic tests use real ZIP/hash/replay and independent PE parser; native gate mocked."""
import hashlib,importlib,io,json,os,pathlib,struct,sys,tempfile,types,unittest,zipfile,zlib
from unittest.mock import patch
import candidate_probe as c
# In a normal project checkout these audited helpers are adjacent to this test.
# No local workspace/recovery path is embedded.
import static_provider as s
import prepare_runtime as replay

def pe(dll=False,extra=None):
    """Generated bounded PE32+ data only; never runnable machine code."""
    b=bytearray(0x600);b[:2]=b'MZ';struct.pack_into('<I',b,0x3c,0x80);b[0x80:0x84]=b'PE\0\0'
    struct.pack_into('<HHIIIHH',b,0x84,0x8664,1,0,0,0,0xf0,0x2000 if dll else 2)
    opt=0x98;struct.pack_into('<H',b,opt,0x20b);struct.pack_into('<Q',b,opt+24,0x140000000)
    struct.pack_into('<I',b,opt+60,0x200);struct.pack_into('<I',b,opt+108,16)
    struct.pack_into('<II',b,opt+112+8,0x1000,40);struct.pack_into('<II',b,opt+112+13*8,0x1100,64)
    struct.pack_into('<IIII',b,opt+0xf0+8,0x400,0x1000,0x400,0x200)
    struct.pack_into('<5I',b,0x200,0,0,0,0x1080,0);b[0x280:0x28d]=b'kernel32.dll\0'
    struct.pack_into('<8I',b,0x300,1,0x1180,0,0,0,0,0,0)
    name=(extra or 'kernel32.dll').encode('ascii')+b'\0';b[0x380:0x380+len(name)]=name
    return bytes(b)

from preflight import pe_preflight as independent_parser

class ParsedSyntheticValidator:
    """Use the committed independent bounded PE parser on generated test data."""
    def pe_machine(self,p,dll):
        data=p.read_bytes();off=struct.unpack_from('<I',data,0x3c)[0];m,=struct.unpack_from('<H',data,off+4);kind,=struct.unpack_from('<H',data,off+22)
        if bool(kind&0x2000)!=dll:raise ValueError('bad PE type')
        return m
    def pe_imports(self,p):
        # The independent preflight parser is deliberately DLL-only. The test
        # adapter changes just the synthetic header kind in memory, never any
        # real file or import data, to exercise normal AND delay parsing.
        b=bytearray(p.read_bytes());off=struct.unpack_from('<I',b,0x3c)[0];struct.pack_into('<H',b,off+22,0x2000)
        x=independent_parser.PE(b);return set(x.imports())|set(x.imports(True))
    def windows_inbox_import(self,n):return n.casefold()=='kernel32.dll'
    def validate_windows_imports(self,exe,runtime):
        if len(runtime)!=1 or runtime[0][0]!='libmpv-2.dll':raise ValueError('wrong closure')
        if any(not self.windows_inbox_import(n) for f in [exe,runtime[0][1]] for n in self.pe_imports(f)):raise ValueError('external import')

def write(p,b):p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(b);return p
class Tests(unittest.TestCase):
    def setUp(self):
        t=tempfile.TemporaryDirectory();self.addCleanup(t.cleanup);self.root=pathlib.Path(t.name).resolve();self.scratch=self.root/'temp';self.scratch.mkdir();self.workspace=self.root/'repo';self.workspace.mkdir()
        self.app=write(self.scratch/'app/nuvio-gpui.exe',pe());self.inspector=write(self.scratch/'inspect/no-console.exe',pe());self.archive=self.scratch/'provider'/s.RELEASE.name;self.archive.parent.mkdir()
        self.probe=write(self.workspace/'tools/verify.ps1',b'synthetic probe');self.license=write(self.workspace/'LICENSE',b'synthetic license');self.pins={x:c.sha(x) for x in (self.probe,self.license)};self.initial=self.pins.copy()
        self.data={name:(pe(True) if name=='libmpv-2.dll' else ('synthetic '+name).encode()) for name in s.OFFICIAL_MEMBERS}
        self.pack();self.calls=0
    def pack(self):
        with zipfile.ZipFile(self.archive,'w') as z:
            for k,v in self.data.items():z.writestr(k,v)
        rows={}
        for name,(size,crc,h,role) in s.OFFICIAL_MEMBERS.items():
            v=self.data[name];rows[name]=(len(v),f'{zlib.crc32(v):08x}',None if role in s.OMITTED_ROLES else hashlib.sha256(v).hexdigest(),role)
        self.static=types.SimpleNamespace(RELEASE=s.ArchivePin(self.archive.name,c.sha(self.archive),self.archive.stat().st_size,'a'*40,1),OFFICIAL_MEMBERS=rows,OMITTED_ROLES=s.OMITTED_ROLES,zip_members=s.zip_members,static_imports=s.static_imports)
    def fixture(self,w):
        a=write(w/'portable-fixture.avi',b'generated test raw');b=write(w/'portable-fixture.mp4',b'generated test compressed');return a,c.sha(a),b,c.sha(b)
    def recheck(self):
        for p,h in self.initial.items():c.exact(p,h)
    def native(self,probe,args):
        self.calls+=1;p=pathlib.Path(args[args.index('-Executable')+1]);self.assertEqual(p.parent.name,'replayed-archive');self.assertEqual(c.sha(p),c.sha(self.app));self.assertEqual(c.sha(p.parent/'libmpv-2.dll'),self.static.OFFICIAL_MEMBERS['libmpv-2.dll'][2]);self.assertTrue((p.parent.parent/'DIAGNOSTIC-DO-NOT-DISTRIBUTE.zip').is_file());self.assertEqual(json.loads((p.parent/'SOURCE-AND-RUNTIME-MANIFEST.json').read_text())['scope'],'ephemeral-diagnostic-only');self.assertEqual(len(json.loads((p.parent/'runtime-files.json').read_text())['files']),2)
    def run_evaluate(self,**changes):
        kwargs=dict(scratch=self.scratch,workspace=self.workspace,commit='a'*40,app=self.app,app_sha=c.sha(self.app),archive=self.archive,origin=c.OFFICIAL_URL,inspector=self.inspector,inspector_sha=c.sha(self.inspector),static=self.static,replay=replay,validator=ParsedSyntheticValidator(),fixtures=self.fixture,probe=self.probe,license_path=self.license,pins=self.pins,recheck_pins=self.recheck,native=self.native,default_absent=lambda:None);kwargs.update(changes);return c._evaluate(**kwargs)
    def clean(self):self.assertFalse(any(self.scratch.glob('nuvio-diagnostic-candidate-*')))
    def test_exact_replay_and_withheld_unread(self):
        orig=zipfile.ZipFile.open
        def checked(z,n,*args,**kw):
            name=n.filename if isinstance(n,zipfile.ZipInfo) else n
            self.assertNotIn(name,s.SDK|s.BDJ_JARS);return orig(z,n,*args,**kw)
        with patch.object(zipfile.ZipFile,'open',checked):r=self.run_evaluate()
        self.assertEqual(self.calls,1);self.assertFalse(r['output_artifact_created']);self.clean()
    def test_origin_refused(self):
        with self.assertRaises(c.Refused):self.run_evaluate(origin='https://example.invalid/fake.zip')
        self.clean()
    def test_input_hash_refused(self):
        with self.assertRaises(c.Refused):self.run_evaluate(app_sha='0'*64)
        self.clean()
    def test_archive_bad_hash(self):
        with self.archive.open('ab') as f:f.write(b'extra')
        with self.assertRaises(c.Refused):self.run_evaluate()
        self.clean()
    def test_extra_provider_member(self):
        with zipfile.ZipFile(self.archive,'a') as z:z.writestr('extra.dll',b'not permitted')
        self.static.RELEASE=s.ArchivePin(self.archive.name,c.sha(self.archive),self.archive.stat().st_size,'a'*40,1)
        with self.assertRaises(ValueError):self.run_evaluate()
        self.clean()
    def test_external_delay_import(self):
        self.data['libmpv-2.dll']=pe(True,'codec2.dll');self.pack()
        with self.assertRaises(ValueError):self.run_evaluate()
        self.assertEqual(self.calls,0);self.clean()
    def test_post_probe_extra_module(self):
        def native(probe,args):
            self.native(probe,args);exe=pathlib.Path(args[1]);write(exe.parent/'extra.dll',b'unknown')
        with self.assertRaises(c.Refused):self.run_evaluate(native=native)
        self.clean()
    def test_post_probe_artifact_drift(self):
        def native(probe,args):self.native(probe,args);pathlib.Path(args[1]).write_bytes(b'drift')
        with self.assertRaises(c.Refused):self.run_evaluate(native=native)
        self.clean()
    def test_native_failure_cleanup(self):
        def native(probe,args):raise c.Refused('native failed')
        with self.assertRaises(c.Refused):self.run_evaluate(native=native)
        self.clean()
    def test_guard_rejects_non_manual_and_wrong_ref(self):
        e={'GITHUB_ACTIONS':'true','RUNNER_ENVIRONMENT':'github-hosted','RUNNER_OS':'Windows','RUNNER_ARCH':'X64','GITHUB_REPOSITORY':c.REPO,'GITHUB_EVENT_NAME':'workflow_dispatch','GITHUB_REF':'refs/heads/main','GITHUB_SHA':'a'*40}
        self.assertEqual(c.guard_env(e,'win32',True),'a'*40)
        for k,v in [('GITHUB_EVENT_NAME','push'),('GITHUB_REF','refs/heads/other'),('GITHUB_REPOSITORY','other/repo'),('GITHUB_SHA','bad')]:
            with self.assertRaises(c.Refused):c.guard_env(e|{k:v},'win32',True)
        with self.assertRaises(c.Refused):c.guard_env(e,'win32',False)
    def test_commit_pin_refuses_changed_tracked_script(self):
        commit='a'*40
        def read(root,*args):return (commit+'\n').encode() if args[0]=='rev-parse' else b'synthetic license'
        self.assertEqual(c.commit_pins(self.workspace,commit,('LICENSE',),reader=read),{self.license:c.sha(self.license)})
        self.license.write_text('mutated');self.assertRaises(c.Refused,c.commit_pins,self.workspace,commit,('LICENSE',),read)
    def test_native_named_assertion_no_raw_output(self):
        hidden=b'private path/token which must not appear'
        self.assertEqual(c.native_failure_phase(b'',b'Actual moving video phases unverified in exact foreground client. '+hidden,1),'native-moving-media')
        self.assertEqual(c.native_failure_phase(hidden,b'Unknown error with content '+hidden,1),'native-unclassified')
        self.assertEqual(c.native_failure_phase(b'',b'Own rule cleanup failed.',1),'native-cleanup')
        self.assertEqual(c.native_failure_phase(b'',b'Actual moving video phases\n\x1b[31munverified in exact foreground client.\x1b[0m',1),'native-moving-media')
        self.assertEqual(c.local_failure_phase(c.Refused('input-digest-drift')),'candidate-input-identity')
        self.assertEqual(c.local_failure_phase(c.Refused('unknown token secret')),'unexpected-diagnostic-failure')
        self.assertEqual(c.native_failure_phase(b'no expected marker',b'',0),'native-success-marker-missing')
        self.assertEqual(c.native_failure_phase(b'x'*(1024*1024+1),b'',1),'native-unclassified')
    def test_native_env_is_scrubbed_and_marker_necessary(self):
        e={'GITHUB_ACTIONS':'true','GITHUB_REPOSITORY':c.REPO,'RUNNER_ENVIRONMENT':'github-hosted','RUNNER_OS':'Windows','RUNNER_TEMP':str(self.scratch),'APPDATA':'synthetic-profile','LOCALAPPDATA':'synthetic-local-profile','GITHUB_TOKEN':'secret','PSModulePath':'untrusted-modules','PATH':'untrusted-path'}
        captured={}
        def native(cmd,**kwargs):
            captured.update(kwargs);return types.SimpleNamespace(returncode=0,stdout=c.SUCCESS.encode(),stderr=b'')
        with patch.dict(os.environ,e,clear=True),patch.object(c,'plain_file',return_value=self.probe),patch.object(c.subprocess,'run',side_effect=native):c.native_probe(self.probe,['-Media','synthetic'])
        self.assertEqual(captured['env']['RUNNER_TEMP'],str(self.scratch));self.assertNotIn('GITHUB_TOKEN',captured['env']);self.assertNotIn('untrusted-modules',captured['env']['PSModulePath']);self.assertNotIn('untrusted-path',captured['env']['PATH'])
        with patch.object(c,'plain_file',return_value=self.probe),patch.object(c.subprocess,'run',return_value=types.SimpleNamespace(returncode=0,stdout=b'fake success',stderr=b'')):
            with self.assertRaisesRegex(c.ProbeFailure,'native-success-marker-missing'):c.native_probe(self.probe,[])
        with patch.object(c,'plain_file',return_value=self.probe),patch.object(c.subprocess,'run',side_effect=c.subprocess.TimeoutExpired('hidden',1)):
            with self.assertRaisesRegex(c.ProbeFailure,'native-timeout'):c.native_probe(self.probe,[])
    def test_checkout_crlf_conversion_refused(self):
        self.license.write_bytes(b'expected\r\n');commit='a'*40
        def read(root,*args):return (commit+'\n').encode() if args[0]=='rev-parse' else b'expected\n'
        with self.assertRaises(c.Refused):c.commit_pins(self.workspace,commit,('LICENSE',),reader=read)
        self.license.write_bytes(b'expected\n');self.assertEqual(c.commit_pins(self.workspace,commit,('LICENSE',),reader=read),{self.license:c.sha(self.license)})
    def test_wrong_fixture_basename_refused(self):
        def f(w):
            a=write(w/'other.avi',b'generated');b=write(w/'portable-fixture.mp4',b'generated mp4');return a,c.sha(a),b,c.sha(b)
        with self.assertRaises(c.Refused):self.run_evaluate(fixtures=f)
        self.clean()
if __name__=='__main__':unittest.main()
