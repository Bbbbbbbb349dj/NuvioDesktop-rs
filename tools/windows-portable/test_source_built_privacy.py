"""Builder/verifier receipt tests with non-executable synthetic PE records."""
import copy
import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch
import source_built_privacy as p

ROOTS=["/synthetic/private-builder"]

def synthetic_pe(body=b"vendor short name GCC /tmp/%sXXXXXX"):
    b=bytearray(1024)
    b[:2]=b"MZ"
    struct.pack_into("<I",b,60,128)
    b[128:132]=b"PE\0\0"
    struct.pack_into("<HHIIIHH",b,132,0x8664,1,7,0,0,240,0x2000)
    opt=152
    struct.pack_into("<H",b,opt,0x20b)
    struct.pack_into("<I",b,opt+60,512)
    struct.pack_into("<I",b,opt+108,16)
    section=opt+240
    b[section:section+6]=b".rdata"
    struct.pack_into("<4I",b,section+8,len(body),0x1000,512,512)
    b[512:512+len(body)]=body
    return bytes(b)

class PrivacyReceipt(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name).resolve()
        self.runtime=self.root/"runtime"
        self.runtime.mkdir()
        self.manifest=self.root/"runtime-build.json"
        self.receipt=self.root/p.RECEIPT_NAME
        self.rows=[]
        for name in ("libmpv-2.dll","avcodec-62.dll"):
            self.write_dll(name,synthetic_pe())
        self.sync()

    def write_dll(self,name,data):
        (self.runtime/name).write_bytes(data)
        row={"name":name,"bytes":len(data),"sha256":hashlib.sha256(data).hexdigest()}
        self.rows=[x for x in self.rows if x["name"]!=name]+[row]

    def sync(self):
        self.manifest.write_bytes(p.encoded({"schema":1,"provider":p.PROVIDER,"target":p.TARGET,"dlls":self.rows}))
        self.manifest_sha=p.hash_bytes(self.manifest.read_bytes())

    def emit(self):
        return p.emit_receipt(self.manifest,self.manifest_sha,self.runtime,ROOTS)

    def verify(self,sha):
        return p.verify_receipt(self.receipt,sha,self.manifest_sha,self.runtime,self.rows)

    def mutate_receipt(self,mutator):
        data=json.loads(self.receipt.read_text())
        mutator(data)
        self.receipt.write_bytes(p.encoded(data))
        return p.hash_bytes(self.receipt.read_bytes())

    def test_exact_emission_and_admission_no_roots_or_strings(self):
        sha=self.emit()
        doc=json.loads(self.receipt.read_text())
        self.assertEqual(self.verify(sha)["receipt_sha256"],sha)
        self.assertEqual(doc["manifest_sha256"],self.manifest_sha)
        self.assertEqual([x["name"] for x in doc["files"]],["avcodec-62.dll","libmpv-2.dll"])
        self.assertEqual(doc["provided_root_count"],1)
        self.assertNotIn(ROOTS[0],self.receipt.read_text())
        self.assertNotIn(str(self.root),self.receipt.read_text())
        self.assertNotIn("vendor short name",self.receipt.read_text())
        self.assertTrue(all(x["total_distinct_hits"]==0 for x in doc["files"]))
        with self.assertRaisesRegex(ValueError,"fresh-receipt"):self.emit()

    def test_hit_or_coverage_or_hash_failure_never_emits(self):
        baseline=synthetic_pe()
        self.write_dll("libmpv-2.dll",synthetic_pe((ROOTS[0]+"/source.c").encode()))
        self.sync()
        with self.assertRaisesRegex(ValueError,"runtime-privacy-hit"):self.emit()
        self.assertFalse(self.receipt.exists())
        self.write_dll("libmpv-2.dll",baseline);self.sync()
        (self.runtime/"extra.dll").write_bytes(baseline)
        with self.assertRaisesRegex(ValueError,"exact-runtime-set"):self.emit()
        self.assertFalse(self.receipt.exists())
        (self.runtime/"extra.dll").unlink()
        (self.runtime/"avcodec-62.dll").unlink()
        with self.assertRaisesRegex(ValueError,"exact-runtime-set"):self.emit()
        self.assertFalse(self.receipt.exists())
        (self.runtime/"avcodec-62.dll").write_bytes(synthetic_pe(b"changed"))
        with self.assertRaisesRegex(ValueError,"runtime-identity"):self.emit()
        self.assertFalse(self.receipt.exists())

    def test_intrinsic_negatives_even_if_receipt_hash_re_pinned(self):
        sha=self.emit()
        good=self.receipt.read_bytes()
        mutations=[
            lambda d:d.update(manifest_sha256="a"*64),
            lambda d:d["tool"].update(scanner_sha256="a"*64),
            lambda d:d["tool"].update(receipt_tool_sha256="a"*64),
            lambda d:d.update(provided_root_count=0),
            lambda d:d["files"].pop(),
            lambda d:d["files"].append(copy.deepcopy(d["files"][0])),
            lambda d:d["files"][0].update(sha256="0"*64),
            lambda d:d["files"][0].update(bytes=1),
            lambda d:d["files"][0]["counts"]["ascii_or_utf8"].update(rdata=1),
            lambda d:d["files"][0]["counts"]["utf16le"].update(debug=False),
            lambda d:d["files"][0].update(total_distinct_hits=1),
            lambda d:d.update(raw_roots=ROOTS),
        ]
        for change in mutations:
            self.receipt.write_bytes(good)
            with self.subTest(change=mutations.index(change)):
                new_sha=self.mutate_receipt(change)
                with self.assertRaises(ValueError):self.verify(new_sha)
        self.receipt.write_bytes(good)
        self.assertEqual(self.verify(sha)["receipt_sha256"],sha)

    def test_review_pin_manifest_and_runtime_drift(self):
        sha=self.emit()
        with self.assertRaisesRegex(ValueError,"review-receipt-pin"):self.verify("a"*64)
        self.receipt.write_bytes(self.receipt.read_bytes()+b" ")
        with self.assertRaisesRegex(ValueError,"review-receipt-pin"):self.verify(sha)
        sha=p.hash_bytes(self.receipt.read_bytes())
        self.assertEqual(self.verify(sha)["receipt_sha256"],sha)
        (self.runtime/"libmpv-2.dll").write_bytes(synthetic_pe(b"new"))
        with self.assertRaisesRegex(ValueError,"runtime-identity"):self.verify(sha)

    def test_missing_roots_or_manifest_pin_refused(self):
        for roots in ([],["/tmp"],[ROOTS[0],ROOTS[0]]):
            with self.assertRaisesRegex(ValueError,"roots-required"):
                p.emit_receipt(self.manifest,self.manifest_sha,self.runtime,roots)
        with self.assertRaisesRegex(ValueError,"manifest-pin"):
            p.emit_receipt(self.manifest,"b"*64,self.runtime,ROOTS)
        self.assertFalse(self.receipt.exists())

    def test_cli_hit_has_no_paths_and_never_creates_receipt(self):
        self.write_dll("libmpv-2.dll",synthetic_pe((ROOTS[0]+"/secret").encode()))
        self.sync()
        env={**os.environ,p.scanner.ROOT_ENV:json.dumps(ROOTS)}
        run=subprocess.run([sys.executable,p.__file__,"emit",str(self.manifest),
                            self.manifest_sha,str(self.runtime)],env=env,capture_output=True,text=True)
        self.assertEqual(run.returncode,1)
        self.assertEqual(run.stderr,"")
        self.assertNotIn(str(self.root),run.stdout)
        self.assertNotIn(ROOTS[0],run.stdout)
        self.assertNotIn("secret",run.stdout)
        self.assertEqual(json.loads(run.stdout)["status"],"blocked")
        self.assertFalse(self.receipt.exists())

    def test_duplicate_json_key_and_tool_identity_drift(self):
        sha=self.emit()
        raw=self.receipt.read_bytes()
        self.receipt.write_bytes(raw.replace(b'"schema": 1',b'"schema": 1,"schema": 1'))
        with self.assertRaisesRegex(ValueError,"runtime-privacy-json"):self.verify(p.hash_bytes(self.receipt.read_bytes()))
        self.receipt.write_bytes(raw)
        with patch.object(p,"tool_identity",return_value={"receipt_tool_sha256":"a"*64,"scanner_sha256":"b"*64}):
            with self.assertRaisesRegex(ValueError,"tool-drift"):self.verify(sha)

if __name__=="__main__":
    unittest.main()
