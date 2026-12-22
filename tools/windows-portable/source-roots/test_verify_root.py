import io,tarfile,hashlib,unittest
from verify_root import verify_tar,gitblob

def fixture(data=b'hello',alter=None,extra=None,omit=False):
 row={'path':'file','mode':'100644','type':'blob','sha':gitblob(data),'size':len(data)};raw=b'100644 file\0'+bytes.fromhex(row['sha']);root=hashlib.sha1(f'tree {len(raw)}\0'.encode()+raw).hexdigest();b=io.BytesIO()
 with tarfile.open(fileobj=b,mode='w:gz') as t:
  r=tarfile.TarInfo('repo-sha');r.type=tarfile.DIRTYPE;t.addfile(r)
  if not omit:
   d=data if alter is None else alter;m=tarfile.TarInfo('repo-sha/file');m.size=len(d);m.mode=0o644;t.addfile(m,io.BytesIO(d))
  if extra:
   m=tarfile.TarInfo(extra);m.size=1;t.addfile(m,io.BytesIO(b'x'))
 b.seek(0);return b,[row],root
class Tests(unittest.TestCase):
 def test_valid(self):self.assertTrue(verify_tar(*fixture(),'repo-sha')['all_tracked_blob_bytes_match'])
 def test_changed(self):self.assertRaises(ValueError,verify_tar,*fixture(alter=b'jello'),'repo-sha')
 def test_missing(self):self.assertFalse(verify_tar(*fixture(omit=True),'repo-sha')['all_tracked_blob_bytes_match'])
 def test_duplicate(self):self.assertRaises(ValueError,verify_tar,*fixture(extra='repo-sha/file'),'repo-sha')
 def test_traversal(self):self.assertRaises(ValueError,verify_tar,*fixture(extra='repo-sha/../x'),'repo-sha')
 def test_nontracked(self):self.assertRaises(ValueError,verify_tar,*fixture(extra='repo-sha/x'),'repo-sha')
 def test_tree_tamper(self):
  b,r,t=fixture();r[0]['sha']='0'*40;self.assertRaises(ValueError,verify_tar,b,r,t,'repo-sha')
if __name__=='__main__':unittest.main()
