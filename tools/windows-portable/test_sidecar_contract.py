"""Synthetic inert PE metadata and private staging tests; never load/run these bytes."""
from contextlib import ExitStack
import hashlib
import json
from pathlib import Path
import shutil
import struct
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
import sidecar_contract as c
import portable_pipeline as p
import test_provider_assembly as pa


def write(path,data):path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(data);return path

def pe(dll,names):
    data=bytearray(1024);data[:2]=b'MZ';struct.pack_into('<I',data,0x3c,0x80);data[0x80:0x84]=b'PE\0\0'
    struct.pack_into('<HHIIIHH',data,0x84,0x8664,1,0,0,0,240,2|(0x2000 if dll else 0));opt=0x98
    struct.pack_into('<H',data,opt,0x20b);struct.pack_into('<I',data,opt+108,16);struct.pack_into('<II',data,opt+120,0x1000,20*(len(names)+1))
    struct.pack_into('<IIII',data,opt+248,512,0x1000,512,512)
    for i,name in enumerate(names):
        off=640+i*24;raw=name.encode()+b'\0';data[off:off+len(raw)]=raw
        struct.pack_into('<IIIII',data,512+i*20,1,0,0,0x1000+off-512,0)
    return bytes(data)

class Validator(pa.Validator):
    def pe_imports(self,path):
        if path.name=='nuvio_engine.dll':return ['bcrypt.dll','crypt32.dll','ws2_32.dll']
        if path.name=='nuvio-usenet.exe':return ['kernel32.dll']
        return ['kernel32.dll']
    def windows_inbox_import(self,name):return name in {'kernel32.dll','bcrypt.dll','crypt32.dll','ws2_32.dll'}

class Fixtures:
    def __init__(self,root,appsha,project_commit):
        self.stage=root/'sidecar-stage';self.stage.mkdir();self.source=root/'sidecar-source';self.source.mkdir()
        self.review=root/'sidecar-review.json';self.pin=root/'notice-pins.json'
        self.eng=write(self.stage/'nuvio_engine.dll',pe(True,['bcrypt.dll','crypt32.dll','ws2_32.dll']))
        self.use=write(self.stage/'nuvio-usenet.exe',pe(False,['kernel32.dll']))
        self.patches={'ENGINE_DLL_SHA':p.a.sha(self.eng),'ENGINE_DLL_SIZE':self.eng.stat().st_size,'USENET_SHA':p.a.sha(self.use),'USENET_SIZE':self.use.stat().st_size,
                      'SOURCES':{key:(pin,None) for key,(pin,_) in c.sc.SOURCES.items()}}
        for k,v in self.patches.items():pass
        license=b'fictional Usenet source notice';self.pin.write_text(json.dumps({'LICENSE':c.sc.git_blob(license)}));notices=[]
        for name in (*c.sc.ENGINE_LICENSES,'BUILD-INFO.txt'):
            f=write(self.stage/'notices/engine'/name,('fictional '+name).encode());notices.append({'path':f.relative_to(self.stage).as_posix(),'bytes':f.stat().st_size,'sha256':p.a.sha(f)})
        f=write(self.stage/'notices/usenet/LICENSE',license);notices.append({'path':f.relative_to(self.stage).as_posix(),'bytes':f.stat().st_size,'sha256':p.a.sha(f)})
        sources={}
        for role,(pin,_) in c.sc.SOURCES.items():
            f=write(self.source/(role+'.tar'),('fictional '+role).encode());sources[role]={'file':f.name,'pin':pin,'sha256':p.a.sha(f),'bytes':f.stat().st_size}
        self.man={'schema':1,'native_tested':False,'redistribution_ready':False,'source_review_required':True,'complete_pe_closure_review_required':True,'ordinary_local_playback_requires_sidecars':False,
                  'file_allowlist':['nuvio_engine.dll','nuvio-usenet.exe'],'notice_allowlist':notices,'source_evidence':sources,'roots':[
                      {'basename':self.eng.name,'kind':'dll','machine':'x86_64','size':self.eng.stat().st_size,'sha256':p.a.sha(self.eng),'source_commit':c.sc.ENGINE_COMMIT,'release':c.sc.ENGINE_RELEASE,'expected_api':c.sc.ENGINE_API,'upstream_inbox_allowlist':c.sc.ENGINE_INBOX.pattern,'imports':['bcrypt.dll','crypt32.dll','ws2_32.dll']},
                      {'basename':self.use.name,'kind':'exe','machine':'x86_64','size':self.use.stat().st_size,'sha256':p.a.sha(self.use),'source_commit':c.sc.USENET_COMMIT,'release':c.sc.USENET_RELEASE,'imports':['kernel32.dll']}]}
        self.mp=self.stage/'sidecars-manifest.json';self.mp.write_text(json.dumps(self.man))
        self.r={'schema':1,'scope':'engine-complete-development-candidate','project_commit':project_commit,'app_sha256':appsha,'manifest_sha256':p.a.sha(self.mp),
               'engine_archive_sha256':c.sc.ENGINE_ARCHIVE_SHA,'usenet_sha256':p.a.sha(self.use),'notice_pins_sha256':p.a.sha(self.pin),'source_evidence':sources,
               'review':{'approved':True,'reviewer':'fictional independent reviewer',**{k:True for k in ('exact_binary_origin_reviewed','complete_corresponding_source_reviewed','all_linked_licenses_and_notices_reviewed','redistribution_terms_reviewed','normal_delay_dynamic_roots_reviewed','native_probe_design_reviewed')}},'private_review_evidence':[]}
        for role in sorted(c.EVIDENCE):
            f=write(self.source/(role+'.txt'),('fictional '+role).encode());self.r['private_review_evidence'].append({'role':role,'file':f.name,'sha256':p.a.sha(f)})
        self.review.write_text(json.dumps(self.r))
    def inspect(self):
        with patch.multiple(c.sc,**self.patches):
            return c.inspect(self.stage,p.a.sha(self.mp),self.source,self.review,p.a.sha(self.review),self.r['app_sha256'],self.r['project_commit'],Validator(),self.pin)

class SidecarTests(unittest.TestCase):
    def setup_fixture(self):
        tmp=tempfile.TemporaryDirectory();self.addCleanup(tmp.cleanup);root=Path(tmp.name).resolve();return root,Fixtures(root,'a'*64,'b'*40)
    def test_exact_typed_independent_roots_and_private_evidence_not_shipped(self):
        root,f=self.setup_fixture();staged=f.inspect();self.assertEqual([(r.name,r.kind) for r in staged.roots],list(c.ROOTS))
        app=write(root/'nuvio-gpui.exe',b'fictional app');dll=write(root/'libmpv-2.dll',b'fictional mpv')
        provider=SimpleNamespace(inventory={'app_sha256':p.a.sha(app),'files':[{'name':dll.name,'sha256':p.a.sha(dll)}]},runtime_dir=root)
        roots=c.common_roots(app,provider,Validator(),staged)
        stage=root/'private-stage';stage.mkdir();files=p.stage_common_roots(roots,stage)
        self.assertEqual({row['name'] for row in files},{'nuvio-gpui.exe','libmpv-2.dll','nuvio_engine.dll','nuvio-usenet.exe'})
        self.assertFalse(any(item[1] in {v[1] for v in staged.nonshippable_evidence} for item in staged.source_entries+staged.notice_entries))
        self.assertEqual(staged.public_manifest['status'],'prepared-only-not-native-verified-not-redistribution-ready');staged.recheck()
        with f.eng.open('ab') as out:out.write(b'drift')
        with self.assertRaises(ValueError):staged.recheck()
    def test_missing_source_notice_probe_evidence_and_unreviewed_native_claim(self):
        for kind in ('source','notice','probe','claims'):
            with self.subTest(kind=kind):
                _,f=self.setup_fixture()
                if kind=='source':(f.source/f.man['source_evidence']['engine-project']['file']).unlink()
                elif kind=='notice':(f.stage/f.man['notice_allowlist'][0]['path']).unlink()
                elif kind=='probe':(f.source/'constrained-native-transport-probe-design.txt').unlink()
                else:
                    f.man['native_tested']=True;f.mp.write_text(json.dumps(f.man));f.r['manifest_sha256']=p.a.sha(f.mp);f.review.write_text(json.dumps(f.r))
                with self.assertRaises((ValueError,OSError)):f.inspect()
    def test_full_candidate_reaches_private_common_stage_but_cannot_release(self):
        assembly=pa.Assembly();case=assembly.setup_case(True);self.addCleanup(assembly.doCleanups)
        f=Fixtures(case.scratch,case.args.binary_sha256,'f'*40)
        shutil.copyfile(c.__file__,case.dirs/Path(c.__file__).name)
        (case.dirs/"sidecars").mkdir();shutil.copyfile(c.sc.__file__,case.dirs/"sidecars/prepare.py")
        pins=case.dirs/"sidecars/usenet-notice-pins.json";shutil.copyfile(f.pin,pins)
        case.args.scope='engine-complete';case.args.sidecar_stage=f.stage;case.args.sidecar_source_root=f.source
        case.args.sidecar_review=f.review;case.args.sidecar_manifest_sha256=p.a.sha(f.mp);case.args.sidecar_review_sha256=p.a.sha(f.review)
        case.review.update(package_scope='engine-complete',sidecar_review_sha256=case.args.sidecar_review_sha256,
             sidecar_manifest_sha256=case.args.sidecar_manifest_sha256,sidecar_contract_sha256=p.a.sha(case.dirs/'sidecar_contract.py'),
             sidecar_prepare_sha256=p.a.sha(case.dirs/'sidecars/prepare.py'),sidecar_notice_pins_sha256=p.a.sha(pins))
        case.args.review.write_text(json.dumps(case.review));case.args.review_sha256=p.a.sha(case.args.review)
        observed=[];real_stage=p.stage_common_roots
        def stage_roots(roots,path):
            observed.extend(row.name for row in roots);return real_stage(roots,path)
        with (patch.multiple(c.sc,**f.patches), patch.object(c,'__file__',str(case.dirs/'sidecar_contract.py')),
                patch.object(c.sc,'__file__',str(case.dirs/'sidecars/prepare.py')),
                patch.object(pa,'Validator',Validator), patch.object(p,'stage_common_roots',side_effect=stage_roots)):
            with self.assertRaisesRegex(ValueError,'engine-complete-native-sidecar-gate-not-established'):assembly.run_case(case)
        self.assertEqual(set(observed),{'nuvio-gpui.exe','libmpv-2.dll','nuvio_engine.dll','nuvio-usenet.exe'})
        self.assertFalse(case.args.output.exists());self.assertEqual(list(case.scratch.glob('engine-complete-private-stage-*')),[])
    def test_independent_root_kind_and_import_policy_fail_closed(self):
        root,f=self.setup_fixture();staged=f.inspect();app=write(root/'nuvio-gpui.exe',b'fictional');dll=write(root/'libmpv-2.dll',b'fictional')
        provider=SimpleNamespace(inventory={'app_sha256':p.a.sha(app),'files':[{'name':dll.name,'sha256':p.a.sha(dll)}]},runtime_dir=root)
        class External(Validator):
            def pe_imports(self,path):return ['unreviewed.dll'] if path.name=='nuvio-usenet.exe' else super().pe_imports(path)
        with self.assertRaisesRegex(ValueError,'unresolved-import'):c.common_roots(app,provider,External(),staged)
        class WrongKind(Validator):
            def pe_machine(self,path,dll):return 0x14c if path.name=='nuvio_engine.dll' else super().pe_machine(path,dll)
        with self.assertRaisesRegex(ValueError,'machine-mismatch'):c.common_roots(app,provider,WrongKind(),staged)
        provider.inventory['files'].append({'name':f.eng.name,'sha256':p.a.sha(f.eng)})
        with self.assertRaisesRegex(ValueError,'collision'):c.common_roots(app,provider,Validator(),staged)

if __name__=='__main__':unittest.main()
