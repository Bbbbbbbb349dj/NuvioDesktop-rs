import hashlib
import pathlib
import tempfile
import unittest
import zipfile
import struct
import prepare_runtime as m

class Test(unittest.TestCase):
 def setUp(self): self.tmp=tempfile.TemporaryDirectory();self.root=pathlib.Path(self.tmp.name)
 def tearDown(self): self.tmp.cleanup()
 def archive(self,names):
  p=self.root/'fixture.zip'
  with zipfile.ZipFile(p,'w') as z:
   for n in names:z.writestr(n,b'fixture-only')
  return p
 def names(self,extras=()):
  return ['nuvio-gpui.exe','libmpv-2.dll',*sorted(m._DOC),*extras]
 def expected(self,names):
  return {n:hashlib.sha256(b'fixture-only').hexdigest() for n in names}
 def test_valid(self):
  names=self.names(['avcodec-test.dll']); p=self.archive(names); out=self.root/'stage'
  self.assertEqual(m.prepare(p,m.sha(p),out,self.expected(names)),self.expected(names))
 def test_digest(self):
  names=self.names();p=self.archive(names)
  with self.assertRaises(ValueError):m.prepare(p,'0'*64,self.root/'stage',self.expected(names))
 def test_missing_runtime_or_docs(self):
  for missing in ('libmpv-2.dll','SOURCE-AND-RUNTIME-MANIFEST.json','LICENSE.txt','runtime-files.json'):
   names=self.names()
   sub=[n for n in names if n!=missing];p=self.archive(sub)
   with self.assertRaises(ValueError):m.prepare(p,m.sha(p),self.root/'stage',self.expected(names))
 def test_invalid_layout(self):
  for n in ('nested/codec.dll','../codec.dll','C:\\codec.dll','codec.dll:alternate','codec.dll.','other.exe','NUL.dll','COM1.dll','README.txt','README.exe','icon.ico','SHA256SUMS'):
   with self.subTest(n=n): self.assertFalse(m.valid_name(n))
 def test_duplicate_case(self):
  names=self.names(); p=self.archive(names+['LIBMPV-2.DLL'])
  with self.assertRaises(ValueError):m.prepare(p,m.sha(p),self.root/'stage',self.expected(names))
 def test_existing_destination(self):
  names=self.names();p=self.archive(names);out=self.root/'stage';out.mkdir()
  with self.assertRaises(ValueError):m.prepare(p,m.sha(p),out,self.expected(names))
 def test_exact_unexpected_dll_and_changed_digest(self):
  names=self.names();p=self.archive(names+["surprise.dll"])
  with self.assertRaises(ValueError):m.prepare(p,m.sha(p),self.root/'stage',self.expected(names))
  p=self.archive(names);expected=self.expected(names);expected['libmpv-2.dll']="0"*64
  with self.assertRaises(ValueError):m.prepare(p,m.sha(p),self.root/'stage',expected)
 def test_generated_riff_and_temporal_phases(self):
  p=self.root/'synthetic.avi';m.generate(p,3); data=p.read_bytes()
  self.assertEqual(data[:4],b'RIFF');self.assertEqual(struct.unpack_from('<I',data,4)[0]+8,len(data))
  self.assertIn(b'AVI ',data[:12]);self.assertIn(b'idx1',data)
  movi=data.index(b'movi')+4; step=8+160*90*3
  phases=[]
  for i in [0,6,12]:
   at=movi+i*step
   self.assertEqual(data[at:at+4],b'00db')
   frame=data[at+8:at+step]; phases.append((frame[:3],frame[80*3:80*3+3]))
  self.assertEqual(phases,[(b'\0\0\xff',b'\xff\0\0'),(b'\xff\0\0',b'\0\0\xff'),(b'\0\0\xff',b'\xff\0\0')])
if __name__=='__main__':unittest.main()
