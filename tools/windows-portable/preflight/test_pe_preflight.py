import importlib.util,io,pathlib,struct,tarfile,unittest
spec=importlib.util.spec_from_file_location('preflight',pathlib.Path(__file__).with_name('pe_preflight.py'));m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
def pe_blob():
 b=bytearray(0x600);b[:2]=b'MZ';struct.pack_into('<I',b,0x3c,0x80);b[0x80:0x84]=b'PE\0\0'
 struct.pack_into('<HHIIIHH',b,0x84,0x8664,1,0,0,0,0xf0,0x2000)
 opt=0x98;struct.pack_into('<H',b,opt,0x20b);struct.pack_into('<Q',b,opt+24,0x140000000);struct.pack_into('<I',b,opt+60,0x200);struct.pack_into('<I',b,opt+108,16)
 struct.pack_into('<II',b,opt+112+8,0x1000,0x90) # includes extra data beyond null descriptor
 struct.pack_into('<II',b,opt+112+13*8,0x1100,64)
 struct.pack_into('<IIII',b,opt+0xf0+8,0x400,0x1000,0x400,0x200)
 struct.pack_into('<5I',b,0x200,0,0,0,0x1080,0);struct.pack_into('<5I',b,0x214,0,0,0,0x1090,0)
 b[0x280:0x28d]=b'KERNEL32.dll\0';b[0x290:0x29b]=b'codec1.dll\0'
 struct.pack_into('<8I',b,0x300,1,0x1180,0,0,0,0,0,0);b[0x380:0x38b]=b'codec2.dll\0'; return b

def tar_members(rows):
 buffer=io.BytesIO()
 with tarfile.open(fileobj=buffer,mode='w') as t:
  for name,data,kind in rows:
   x=tarfile.TarInfo(name);x.type=kind;x.size=len(data);t.addfile(x,io.BytesIO(data))
 buffer.seek(0);return tarfile.open(fileobj=buffer,mode='r:')

def desc(name,version='1-1'):
 return ('%NAME%\n'+name+'\n\n%VERSION%\n'+version+'\n\n%SHA256SUM%\n'+'a'*64+'\n').encode()
class Test(unittest.TestCase):
 def test_imports(self):
  p=m.PE(pe_blob());self.assertEqual(p.imports(),['codec1.dll','kernel32.dll']);self.assertEqual(p.imports(True),['codec2.dll'])
 def test_wrong_machine(self):
  b=pe_blob();struct.pack_into('<H',b,0x84,0x14c)
  with self.assertRaises(ValueError):m.PE(b)
 def test_unbacked_rva(self):
  b=pe_blob();struct.pack_into('<I',b,0x20c,0x9000)
  with self.assertRaises(ValueError):m.PE(b).imports()
 def test_invalid_delay_mode(self):
  b=pe_blob();struct.pack_into('<I',b,0x300,2)
  with self.assertRaises(ValueError):m.PE(b).imports(True)
 def test_nonname(self):
  b=pe_blob();b[0x290:0x29b]=b'../bad.dll\0'
  with self.assertRaises(ValueError):m.PE(b).imports()
 def test_exact_member(self):
  with tar_members([(m.ROOT_MEMBER,bytes(pe_blob()),tarfile.REGTYPE)]) as t:self.assertEqual(m.mpv_binary(t),pe_blob())
 def test_duplicate_member(self):
  with tar_members([(m.ROOT_MEMBER,b'a',tarfile.REGTYPE),(m.ROOT_MEMBER,b'b',tarfile.REGTYPE)]) as t:
   with self.assertRaises(ValueError):m.mpv_binary(t)
 def test_nonregular_member(self):
  with tar_members([(m.ROOT_MEMBER,b'',tarfile.SYMTYPE)]) as t:
   with self.assertRaises(ValueError):m.mpv_binary(t)
 def test_files_mapping(self):
  pkg='mingw-w64-ucrt-x86_64-codec'; key=pkg+'-1-1'
  other='mingw-w64-ucrt-x86_64-other'; okey=other+'-1-1'
  rows=[(key+'/desc',desc(pkg),tarfile.REGTYPE),(key+'/files',b'%FILES%\nucrt64/bin/codec1.dll\nucrt64/lib/codec2.dll\n',tarfile.REGTYPE),(okey+'/desc',desc(other),tarfile.REGTYPE),(okey+'/files',b'%FILES%\nucrt64/bin/codec1.dll\n',tarfile.REGTYPE)]
  with tar_members(rows) as t:
   r=m.files_candidates(t,{'codec1.dll','codec2.dll'});self.assertEqual(len(r['codec1.dll']),2);self.assertEqual(r['codec2.dll'],[])
 def test_unpaired_desc(self):
  pkg='mingw-w64-ucrt-x86_64-codec';key=pkg+'-1-1'
  with tar_members([(key+'/files',b'%FILES%\nucrt64/bin/codec1.dll\n',tarfile.REGTYPE)]) as t:
   with self.assertRaises(ValueError):m.files_candidates(t,{'codec1.dll'})
 def test_inbox_conservative(self):
  self.assertTrue(m.os_candidate('kernel32.dll'));self.assertTrue(m.os_candidate('api-ms-win-core-example.dll'));self.assertFalse(m.os_candidate('vcruntime140.dll'));self.assertFalse(m.os_candidate('codec1.dll'))
if __name__=='__main__':unittest.main()
