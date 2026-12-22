import hashlib,importlib.util,pathlib,unittest
spec=importlib.util.spec_from_file_location('builder',pathlib.Path(__file__).with_name('build-official-account.py'))
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
# Entirely fabricated token shape for unit tests; never a usable key.
KEY='sb_publishable_'+'x'*31
URL='https://api.nuvio.tv'
def input_(url=URL,key=KEY,extra=''):
    raw=f'NUVIO_CLOUD_URL={url}\nNUVIO_CLOUD_PUBLISHABLE_KEY={key}\n{extra}'.encode()
    return raw,hashlib.sha1(f'blob {len(raw)}\0'.encode()+raw).hexdigest()
class Test(unittest.TestCase):
    def test_exact(self):self.assertEqual(m.extract(*input_()),(URL,KEY))
    def test_blob_mismatch(self):
        raw,pin=input_()
        with self.assertRaises(m.Refused):m.extract(raw+b'\n',pin)
    def test_origin(self):
        for url in [URL+'/',URL+'.example',URL+'?x=1',URL+':443','http://api.nuvio.tv','https://user@api.nuvio.tv']:
            with self.assertRaises(m.Refused):m.extract(*input_(url=url))
    def test_key(self):
        for key in ['sb_secret_'+'x'*36,KEY[:-1],KEY+'x',KEY[:-1]+'!',KEY+' ','Bearer '+KEY]:
            with self.assertRaises(m.Refused):m.extract(*input_(key=key))
    def test_duplicate(self):
        with self.assertRaises(m.Refused):m.extract(*input_(extra='NUVIO_CLOUD_URL='+URL))
    def test_unrelated_fields_not_interpreted(self):
        self.assertEqual(m.extract(*input_(extra='UNRELATED=fixture\nUNRELATED=ignored')),(URL,KEY))
if __name__=='__main__':unittest.main()
