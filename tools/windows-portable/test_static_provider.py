import copy
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
import zipfile
import zlib
from unittest.mock import patch

import static_provider as s
from audit import AuditBlocked


def h(data):return hashlib.sha256(data).hexdigest()
def member(path,data,role):
    return {"path":path,"sha256":None if role in s.OMITTED_ROLES else h(data),"size":len(data),
            "crc32":f"{zlib.crc32(data):08x}","type":"regular","role":role}
class Validator:
    def pe_machine(self,p,dll):return 0x8664
    def pe_imports(self,p):return {"kernel32.dll"}
    def windows_inbox_import(self,name):return name=="kernel32.dll"
    def validate_windows_imports(self,exe,runtime):assert len(runtime)==1

class StaticProviderTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name).resolve();self.stage=self.root/'stage';self.stage.mkdir()
        self.exe=self.root/'nuvio-gpui.exe';self.exe.write_bytes(b'fake exe')
        self.archive=self.root/'synthetic.zip';self.review=self.root/'review.json';self.src=self.root/'src';self.src.mkdir()
        self.data={'libmpv-2.dll':b'synthetic non-PE test bytes','include/mpv/client.h':b'header','LICENSE.txt':b'notice'}
        with zipfile.ZipFile(self.archive,'w') as z:
            for k,v in self.data.items():z.writestr(k,v)
        self.pin=s.ArchivePin(self.archive.name,h(self.archive.read_bytes()),self.archive.stat().st_size,'a'*40,1)
        self.build=s.BuildPin(2,1,'a'*40,'b'*64,'c'*40,'d'*40)
        self.r={"provider":s.PROVIDER,"archive":self.pin.__dict__.copy(),"build":self.build.__dict__.copy(),
           "project_source_commit":"f"*40,"app_sha256":h(self.exe.read_bytes()),
           "review":{"approved":True,"scope":"private-development-recipients","reviewer":"invented unit-test reviewer",
           **{k:True for k in ('exact_archive_provenance_authenticated','immutable_builder_recipe_authenticated',
               'current_security_applicability_reviewed','linked_ffmpeg_version_and_flags_reviewed',
               'complete_static_dependency_sources_reviewed','notices_complete','native_dependency_closure_reviewed',
               'runtime_loaded_components_reviewed','redistribution_terms_reviewed','libmpv_abi_reviewed')},
           "non_dll_runtime_required":False,"external_runtime_dll_required":False},
           "members":[member(k,v,role) for (k,v),role in zip(self.data.items(),['runtime','header','notice'])],
           "source_components":[],"private_review_evidence":[]}
        for role,commit in [('mpv-source','a'*40),('mpv-recipe','a'*40),('ffmpeg-source','d'*40),('ffmpeg-recipe','c'*40),
                            ('dependency-manifest',None),('build-scripts',None),('license-notices',None)]:
            f=self.src/(role+'.txt');f.write_text('invented '+role)
            self.r['source_components'].append({'file':f.name,'sha256':h(f.read_bytes()),'role':role,
                'url':'https://example.invalid/release/'+(commit or '1.2.3')+'/'+f.name,'commit':commit,
                'exact_correspondence_reviewed':True,'immutable_origin_reviewed':True,'redistribution_reviewed':True})
        for role in ['hosted-artifact-provenance','producer-image-provenance','source-dependency-inventory','linked-runtime-build-and-abi','security-review','rights-review']:
            f=self.src/(role+'.txt');f.write_text('invented '+role)
            self.r['private_review_evidence'].append({'file':f.name,'sha256':h(f.read_bytes()),'role':role})
    def run_prepare(self,r=None,validator=None,pin=None):
        self.review.write_text(json.dumps(self.r if r is None else r))
        return s._prepare(self.exe,self.archive,self.review,h(self.review.read_bytes()),self.src,self.stage,
                          validator or Validator(),pin or self.pin,self.build,"f"*40)
    def test_exact_fictional_provider_and_source_inventory(self):
        result=self.run_prepare()
        self.assertEqual(list(self.stage.iterdir()),[result.runtime]);self.assertEqual(result.runtime.read_bytes(),self.data['libmpv-2.dll'])
        self.assertEqual(len(result.source_entries),7)
        self.assertEqual(len(result.public_provider_manifest['review_evidence_sha256']),6)
        result.recheck()
        (self.src/'ffmpeg-source.txt').write_text('drift')
        with self.assertRaises(AuditBlocked):result.recheck()
    def test_production_pin_rejects_synthetic_archive(self):
        self.review.write_text(json.dumps(self.r))
        with self.assertRaises(AuditBlocked):s.prepare(self.exe,self.archive,self.review,h(self.review.read_bytes()),self.src,self.stage,Validator(),"f"*40)
    def test_reject_stale_msys_and_missing_sources_or_evidence(self):
        mutations=[lambda r:r.update(provider='msys2'),lambda r:r.update(project_source_commit="e"*40),lambda r:r.update(app_sha256="e"*64),lambda r:r.update(package_sources=[]),
            lambda r:r['archive'].update(sha256='0'*64),lambda r:r['build'].update(ffmpeg_source_commit='e'*40),
            lambda r:r['review'].update(approved=False),lambda r:r['review'].update(current_security_applicability_reviewed=False),
            lambda r:r['review'].update(non_dll_runtime_required=True),lambda r:r['source_components'].pop(),
            lambda r:r['source_components'][2].update(commit='e'*40),lambda r:r['source_components'][0].update(url='https://example.invalid/main/'+('a'*40)),
            lambda r:r['private_review_evidence'].pop()]
        for alter in mutations:
            with self.subTest(alter=alter):
                r=copy.deepcopy(self.r);alter(r)
                with self.assertRaises(AuditBlocked):self.run_prepare(r)
    def test_jars_or_external_runtime_fail_review(self):
        for path in ('libbluray-j2se-1.5.1.jar','extra.dll','helper.exe','firmware.bin'):
            with self.subTest(path=path):
                r=copy.deepcopy(self.r);r['members'].append(member(path,b'a','documentation'))
                with self.assertRaises(AuditBlocked):self.run_prepare(r)
    def test_exact_reviewed_bdj_is_withheld_never_written(self):
        data={name:b"invented jar for synthetic test" for name in s.BDJ_JARS}
        with zipfile.ZipFile(self.archive,'a') as z:
            for k,v in data.items():z.writestr(k,v)
        pin=s.ArchivePin(self.archive.name,h(self.archive.read_bytes()),self.archive.stat().st_size,self.pin.mpv_commit,1)
        r=copy.deepcopy(self.r);r['archive']=pin.__dict__.copy()
        for k,v in data.items():r['members'].append(member(k,v,'withheld-bdj'))
        with self.assertRaisesRegex(AuditBlocked,'bdj-withholding'):self.run_prepare(r,pin=pin)
        r['review'].update(feature_scope='local-and-stream-playback-development-no-bdj',bdj_unreachable_in_reviewed_app_routes=True,bdj_omission_in_development_scope_reviewed=True)
        r['app_route_review_commit']='f'*40
        with self.assertRaisesRegex(AuditBlocked,'evidence-role-missing'):self.run_prepare(r,pin=pin)
        f=self.src/'app-bdj-route-reachability-review.txt';f.write_text('fictional review')
        r['private_review_evidence'].append({'role':'app-bdj-route-reachability-review','file':f.name,'sha256':h(f.read_bytes())})
        orig=zipfile.ZipFile.open
        def open_checked(z,name,*args,**kw):
            self.assertNotIn(name.filename if isinstance(name,zipfile.ZipInfo) else name,s.BDJ_JARS)
            return orig(z,name,*args,**kw)
        with patch.object(zipfile.ZipFile,'open',open_checked):result=self.run_prepare(r,pin=pin)
        self.assertEqual(list(self.stage.iterdir()),[result.runtime]);self.assertEqual(set(result.public_provider_manifest['withheld_bdj_members']),s.BDJ_JARS)
        result.recheck()
    def test_sdk_omission_is_exact_and_unread_and_byte_drift_refused(self):
        data={name:b"invented SDK payload" for name in s.SDK}
        # One SDK header already listed/read in base fixture; rewrite archive as exact unique set.
        original={k:v for k,v in self.data.items() if k not in s.SDK}
        with zipfile.ZipFile(self.archive,'w') as z:
            for k,v in (original|data).items():z.writestr(k,v)
        pin=s.ArchivePin(self.archive.name,h(self.archive.read_bytes()),self.archive.stat().st_size,self.pin.mpv_commit,1)
        r=copy.deepcopy(self.r);r['archive']=pin.__dict__.copy()
        r['members']=[m for m in r['members'] if m['path'] not in s.SDK]+[member(k,v,'withheld-sdk') for k,v in data.items()]
        with self.assertRaisesRegex(AuditBlocked,'sdk-withholding'):self.run_prepare(r,pin=pin)
        r['review'].update(feature_scope='local-and-stream-playback-development-no-bdj',sdk_omission_in_development_scope_reviewed=True,sdk_headers_and_import_library_not_runtime_reviewed=True)
        f=self.src/'sdk-omission-review.txt';f.write_text('fictional review')
        r['private_review_evidence'].append({'role':'sdk-omission-review','file':f.name,'sha256':h(f.read_bytes())})
        # Metadata mismatch rejects even when the approved synthetic archive SHA is unchanged.
        for field,value in [('crc32','00000000'),('size',999),('type','symlink'),('sha256','a'*64)]:
            changed=copy.deepcopy(r);changed['members'][-1][field]=value
            with self.subTest(field=field),self.assertRaises(AuditBlocked):self.run_prepare(changed,pin=pin)
        original_open=zipfile.ZipFile.open
        def open_checked(z,name,*args,**kw):
            self.assertNotIn(name.filename if isinstance(name,zipfile.ZipInfo) else name,s.SDK)
            return original_open(z,name,*args,**kw)
        with patch.object(zipfile.ZipFile,'open',open_checked):
            result=self.run_prepare(r,pin=pin);result.recheck()
        self.assertEqual(list(self.stage.iterdir()),[result.runtime]);self.assertEqual(set(result.public_provider_manifest['withheld_sdk_members']),s.SDK)
        with self.archive.open('ab') as out:out.write(b'drift')
        with self.assertRaisesRegex(AuditBlocked,'input-drift'):result.recheck()
    def test_official_layout_is_exactly_independently_pinned(self):
        r=copy.deepcopy(self.r);r['archive']=s.RELEASE.__dict__.copy();r['build']=s.BUILD.__dict__.copy()
        r['members']=[dict(path=name,size=size,crc32=crc,sha256=sha,role=role,type='regular') for name,(size,crc,sha,role) in s.OFFICIAL_MEMBERS.items()]
        r['review'].update(feature_scope='local-and-stream-playback-development-no-bdj',bdj_unreachable_in_reviewed_app_routes=True,bdj_omission_in_development_scope_reviewed=True,sdk_omission_in_development_scope_reviewed=True,sdk_headers_and_import_library_not_runtime_reviewed=True)
        r['app_route_review_commit']='f'*40
        self.assertEqual(len(s.bind_review(r,s.RELEASE,s.BUILD)[0]),11)
        r['members'][0]['crc32']='00000000'
        with self.assertRaisesRegex(AuditBlocked,'metadata-pin-drift'):s.bind_review(r,s.RELEASE,s.BUILD)
    def test_unexpected_import_even_if_mock_static(self):
        class External(Validator):
            def pe_imports(self,p):return {'kernel32.dll','unexpected.dll'}
        with self.assertRaisesRegex(AuditBlocked,'external-runtime-import'):self.run_prepare(validator=External())
    def test_paths_rejected(self):
        for name in ('../bad','C:/bad','/foo','include//bad','include/../bad','include/bad.','foo\\bar','AUX.txt','CON','name:stream'):
            with self.subTest(name=name),self.assertRaises(AuditBlocked):s.verify_path(name)
    def test_unlisted_case_duplicate_traversal_and_symbolic_members(self):
        for name in ('Extra.txt','LIBMPV-2.dll','include/../bad','include/MPV/a.h','link.txt'):
            with self.subTest(name=name):
                with zipfile.ZipFile(self.archive,'w') as z:
                    for k,v in self.data.items():z.writestr(k,v)
                    entry=zipfile.ZipInfo(name)
                    if name=='link.txt':entry.create_system=3;entry.external_attr=0o120777<<16
                    z.writestr(entry,b'bad')
                newpin=s.ArchivePin(self.archive.name,h(self.archive.read_bytes()),self.archive.stat().st_size,self.pin.mpv_commit,1)
                r=copy.deepcopy(self.r);r['archive']=newpin.__dict__.copy()
                with self.assertRaises(AuditBlocked):self.run_prepare(r,pin=newpin)
    def test_source_file_reparse_refused(self):
        f=self.src/'ffmpeg-source.txt';payload=f.read_bytes();f.unlink();other=self.root/'other';other.write_bytes(payload)
        f.symlink_to(other)
        with self.assertRaises(AuditBlocked):self.run_prepare()
    def test_wrong_inner_hash(self):
        self.r['members'][0]['sha256']='f'*64
        with self.assertRaisesRegex(AuditBlocked,'hash-drift'):self.run_prepare()
    def test_wrong_pe_machine(self):
        class Wrong(Validator):
            def pe_machine(self,p,dll):return 0x14c
        with self.assertRaisesRegex(AuditBlocked,'wrong-machine'):self.run_prepare(validator=Wrong())

if __name__=='__main__':unittest.main()
