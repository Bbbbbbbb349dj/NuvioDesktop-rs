from pathlib import Path
import hashlib
import io
import tempfile
import unittest
import urllib.request

import receive_candidate as r

DATA=b"new synthetic transport fixture"
H=hashlib.sha256(DATA).hexdigest()
SIGNED="https://release-assets.githubusercontent.com/github-production-release-asset/10/aba3-6628?opaque=not-a-real-token"

class Response(io.BytesIO):
    def __init__(self,body,url,headers):
        super().__init__(body)
        self.url=url; self.headers=headers; self.status=200
    def geturl(self):
        return self.url

class ReceiverTests(unittest.TestCase):
    def test_exact_bytes_and_no_forwarded_auth(self):
        red=r.AssetRedirect()
        original=urllib.request.Request(r.OFFICIAL_URL,headers={"Authorization":"synthetic"})
        second=red.redirect_request(original,None,302,"",{},SIGNED)
        self.assertIsNone(second.get_header("Authorization"))
        with self.assertRaises(r.Refused):
            red.redirect_request(second,None,302,"",{},SIGNED)
        class Opener:
            def open(self,req,timeout):
                return Response(DATA,SIGNED,{"Content-Length":str(len(DATA))})
        with tempfile.TemporaryDirectory() as d:
            root=Path(d).resolve()
            self.assertEqual(r.receive(Opener(),red,root,digest=H,size=len(DATA)).read_bytes(),DATA)
    def test_redirect_origin(self):
        for target in ("https://example.invalid/x",SIGNED.replace("https:","http:"),SIGNED.replace("release-assets.","login@release-assets."),SIGNED.replace("github-production-release-asset","other"),SIGNED+"#frag"):
            with self.subTest(target=target),self.assertRaises(r.Refused):
                r.AssetRedirect().redirect_request(urllib.request.Request(r.OFFICIAL_URL),None,302,"",{},target)
    def test_drift_is_deleted(self):
        for raw,headers,url in [(DATA+b"X",{},r.OFFICIAL_URL),(DATA[:-1],{},r.OFFICIAL_URL),(b"X"*len(DATA),{},r.OFFICIAL_URL),(DATA,{"Content-Length":"1"},r.OFFICIAL_URL),(DATA,{"Content-Encoding":"gzip"},r.OFFICIAL_URL),(DATA,{},"https://other.invalid/private")]:
            class Opener:
                def open(self,req,timeout):
                    return Response(raw,url,headers)
            with self.subTest(headers=headers,n=len(raw)),tempfile.TemporaryDirectory() as d:
                root=Path(d).resolve()
                with self.assertRaises(r.Refused):
                    r.receive(Opener(),r.AssetRedirect(),root,digest=H,size=len(DATA))
                self.assertEqual(list(root.iterdir()),[])
if __name__=="__main__":
    unittest.main()
