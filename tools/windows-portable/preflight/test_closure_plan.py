import importlib.util,io,pathlib,sys,tarfile,unittest
sys.path.insert(0,str(pathlib.Path(__file__).parent));import closure_plan as m;import inspect_package as inspect;from test_pe_preflight import pe_blob,tar_members
prefix='mingw-w64-ucrt-x86_64-'
def owner(name,version='1-1',digest='a'*64):return {'name':prefix+name,'version':version,'archive_sha256':digest}
def info(*rows):return {'installed_ucrt_records':list(rows)}
def rec(o,dlls,installed):
 return {'scope':'public developer static metadata only','signature_validated':True,'archive_sha256':o['archive_sha256'],'identity':{**o,'installed_ucrt_records':installed},'dlls':dlls}
def dll(*deps):return {'sha256':'b'*64,'machine':'x86_64','normal_imports':list(deps),'delay_imports':[]}
def root(*deps):return {'member_sha256':'b'*64,'normal_imports':list(deps),'delay_imports':[]}
class Test(unittest.TestCase):
 def test_no_build_never_select(self):self.assertEqual(m.select('libcurl-4.dll',[owner('curl'),owner('curl-gnutls')],None)['state'],'requires_importer_buildinfo')
 def test_exact_provider(self):
  a,b=owner('curl'),owner('curl-gnutls');r=m.select('libcurl-4.dll',[a,b],info(prefix+'curl-gnutls-1-1-any'));self.assertEqual(r['owner'],b)
 def test_exact_epoch(self):
  c=owner('lua','1:1.2-3');r=m.select('lua51.dll',[c],info(prefix+'lua-1:1.2-3-any'));self.assertEqual(r['owner'],c)
 def test_wrong_version_blocks(self):self.assertIn('stale',m.select('x.dll',[owner('codec')],info(prefix+'codec-0.8-2-any'))['state'])
 def test_ambiguous_providers(self):self.assertEqual(m.select('lua51.dll',[owner('lua'),owner('luajit')],info(prefix+'lua-1-1-any',prefix+'luajit-1-1-any'))['state'],'ambiguous_build_owner')
 def test_unrelated_prefix_not_stale(self):self.assertEqual(m.select('x.dll',[owner('codec')],info(prefix+'codec-2-extra-1-1-any'))['state'],'no_exact_build_owner')
 def test_root_metadata_only_frontier(self):
  o=owner('mpv');r=m.plan(root('codec.dll'),[],{'codec.dll':[owner('codec')]},o);self.assertEqual(r['next_package_proposals'][0]['requested_dlls'],[]);self.assertEqual(r['next_package_proposals'][0]['name'],o['name']);self.assertFalse(r['static_candidate_closure_complete'])
 def test_grouped_next_frontier(self):
  o=owner('mpv');c=owner('codec');r=m.plan(root('a.dll','b.dll'),[rec(o,{},[prefix+'codec-1-1-any'])],{'a.dll':[c],'b.dll':[c]},o);self.assertEqual(r['next_package_proposals'][0]['requested_dlls'],['a.dll','b.dll'])
 def test_cycle_dedup(self):
  o=owner('mpv');c=owner('codec');r=m.plan(root('a.dll'),[rec(o,{},[prefix+'codec-1-1-any']),rec(c,{'a.dll':dll('libmpv-2.dll')},[prefix+'mpv-1-1-any'])],{'a.dll':[c],'libmpv-2.dll':[o]},o);self.assertTrue(r['static_candidate_closure_complete']);self.assertEqual(r['visited_dlls'],['a.dll','libmpv-2.dll'])
 def test_unreachable_rejected(self):
  o=owner('mpv');c=owner('codec')
  with self.assertRaises(ValueError):m.plan(root(),[rec(c,{'a.dll':dll()},[])],{},o)
 def test_os_ambiguity_not_package(self):self.assertEqual(m.select('opengl32.dll',[owner('mesa')],None)['state'],'os_or_api_candidate')
class InspectTest(unittest.TestCase):
 def records(self):
  pkg=prefix+'codec';name={'name':pkg,'version':'1-1','requested_dlls':['a.dll']}
  pkginfo=f'pkgname = {pkg}\npkgver = 1-1\narch = any\n'.encode();buildinfo=(f'format = 2\npkgname = {pkg}\npkgbase = codec\npkgver = 1-1\npkgarch = any\npkgbuild_sha256sum = '+ 'a'*64+'\ninstalled = '+prefix+'mpv-1-1-any\npackager = unrelated public text\n').encode();return name,pkginfo,buildinfo
 def test_exact_metadata_only(self):
  a,p,b=self.records();a['requested_dlls']=[]
  with tar_members([('.PKGINFO',p,tarfile.REGTYPE),('.BUILDINFO',b,tarfile.REGTYPE),('ucrt64/bin/other.dll',b'not a PE',tarfile.REGTYPE)]) as t:
   meta,dlls=inspect.requested_members(t,a);self.assertEqual(dlls,{});self.assertNotIn('packager',meta);self.assertEqual(meta['pkgbuild_sha256sum'],'a'*64)
 def test_requested_member(self):
  a,p,b=self.records()
  with tar_members([('.PKGINFO',p,tarfile.REGTYPE),('.BUILDINFO',b,tarfile.REGTYPE),('ucrt64/bin/a.dll',bytes(pe_blob()),tarfile.REGTYPE),('ucrt64/bin/other.dll',b'not a PE',tarfile.REGTYPE)]) as t:
   _,dlls=inspect.requested_members(t,a);self.assertEqual(dlls['a.dll']['delay_imports'],['codec2.dll'])
 def test_wrong_version(self):
  a,p,b=self.records();a['version']='2-1'
  with self.assertRaises(ValueError):inspect.identity(p,b,a)
 def test_signature_fingerprint(self):
  a={'signing_fingerprint':'A'*40,'primary_fingerprint':'B'*40};line='[GNUPG:] VALIDSIG '+'A'*40+' 2026 1 0 4 0 1 10 00 '+'B'*40;inspect.check_status(line,a)
  with self.assertRaises(ValueError):inspect.check_status(line+'\n[GNUPG:] REVKEYSIG X',a)
  with self.assertRaises(ValueError):inspect.check_status(line.replace('B'*40,'C'*40),a)
if __name__=='__main__':unittest.main()
