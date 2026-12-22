"""Synthetic source-only tests. No real private roots and no PE execution."""
import json
from pathlib import Path
import os
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import check_pe_privacy as gate

HERE=Path(__file__).resolve().parent

def pe_fixture(rdata=b"", debug=b"", text=b"", tail=b""):
    """Tiny synthetic x64 structure, not runnable; includes COFF long debug name."""
    header=bytearray(512)
    header[:2]=b"MZ"
    struct.pack_into("<I",header,60,128)
    header[128:132]=b"PE\0\0"
    struct.pack_into("<HHIIIHH",header,132,0x8664,3,7,2048,0,240,0x2022)
    op=152
    struct.pack_into("<H",header,op,0x20b)
    struct.pack_into("<I",header,op+60,512)
    struct.pack_into("<I",header,op+108,16)
    payload=bytearray()
    for i,(name,body) in enumerate([(b".rdata",rdata),(b"/4",debug),(b".text",text)]):
        assert len(body)<=512
        h=op+240+i*40
        header[h:h+len(name)]=name
        struct.pack_into("<4I",header,h+8,len(body),0x1000*(i+1),512,512*(i+1))
        payload.extend(body+b"\0"*(512-len(body)))
    longname=b".debug_info\0"
    return bytes(header+payload+struct.pack("<I",4+len(longname))+longname+tail)

class Privacy(unittest.TestCase):
    def test_exact_ascii_utf16_debug_rdata_and_tail_counts(self):
        root="/private/build/account-42"
        data=pe_fixture(
            b"vendor build account-42\0"+(root+"/main.c").encode()+b"\0",
            (root+"/header.h").encode("utf-16le")+b"\0\0",
            b"/other/build/account-42-vendor\0 account-42",
            root.encode()+b"\0",
        )
        result=gate.scan_pe(data,[root,"/private/build"])
        self.assertEqual(result["status"],"blocked")
        self.assertEqual(result["total_distinct_hits"],3)
        # Exact root variants overlap on the same offsets, not double counted.
        self.assertEqual(result["counts"]["ascii_or_utf8"]["rdata"],1)
        self.assertEqual(result["counts"]["ascii_or_utf8"]["outside_sections"],1)
        self.assertEqual(result["counts"]["utf16le"]["debug"],1)
        self.assertEqual(result["counts"]["ascii_or_utf8"]["text"],0)

    def test_short_vendor_text_not_private_and_sibling_boundary(self):
        root="/synthetic/private-build-42"
        data=pe_fixture(b"private-build-42 vendor text GCC Windows /tmp/%sXXXXXX\0",
            b"example debug vendor /synthetic/private-build-420/file",
            b"/synthetic/private-build-42-elsewhere/file\0")
        result=gate.scan_pe(data,[root])
        self.assertEqual(result["status"],"clear_for_supplied_markers")
        self.assertEqual(result["total_distinct_hits"],0)

    def test_windows_case_slash_escape_and_exact_boundary(self):
        root="C:\\Users\\Synthetic User\\work"
        data=pe_fixture(
            b"c:/users/synthetic user/work/a.c\0",
            (root.replace(chr(92), chr(92)*2) + chr(92)*2 + "b.c").encode("utf-16le")+b"\0\0",
            b"C:/Users/Synthetic User/workbench/file\0 Synthetic User",
        )
        result=gate.scan_pe(data,[root])
        self.assertEqual(result["total_distinct_hits"],2)
        self.assertEqual(result["counts"]["ascii_or_utf8"]["rdata"],1)
        self.assertEqual(result["counts"]["utf16le"]["debug"],1)

    def test_header_and_cross_region_hits(self):
        root="/private/example"
        data=bytearray(pe_fixture())
        data[64:64+len(root)]=root.encode()
        # At end of rdata and beginning of debug: no actual single mapped section.
        at=1024-len(root)//2
        data[at:at+len(root)]=root.encode()
        result=gate.scan_pe(bytes(data),[root])
        self.assertEqual(result["counts"]["ascii_or_utf8"]["outside_sections"],1)
        self.assertEqual(result["counts"]["ascii_or_utf8"]["cross_region"],1)

    def test_invalid_pe_or_root_fails_closed(self):
        for bad in (b"MZ",b"not pe",pe_fixture()[:800]):
            with self.assertRaises(gate.InvalidInput):gate.scan_pe(bad,["/private/example"])
        bad=bytearray(pe_fixture())
        struct.pack_into("<I",bad,152+240+40+20,512) # overlap second section
        with self.assertRaises(gate.InvalidInput):gate.scan_pe(bytes(bad),["/private/example"])
        for roots in ([],["build"],["/tmp"],["C:\\"],["/private/../example"],["/bad\nroot/path"]):
            with self.assertRaises(gate.InvalidInput):gate.scan_pe(pe_fixture(),roots)
        with patch.object(gate,"MAX_DISTINCT_HITS",1):
            with self.assertRaises(gate.EvidenceLimit):gate.scan_pe(pe_fixture(b"/private/example\0/private/example\0"),["/private/example"])

    def test_cli_no_paths_markers_or_string_contents_disclosed(self):
        marker="/private/synthetic-root"
        with tempfile.TemporaryDirectory() as tmp:
            p=Path(tmp)/"artifact-private-name.dll";p.write_bytes(pe_fixture((marker+"/secret-data").encode()))
            env={**os.environ,gate.ROOT_ENV:json.dumps([marker])}
            run=subprocess.run([sys.executable,str(HERE/"check_pe_privacy.py"),str(p)],env=env,capture_output=True,text=True)
            self.assertEqual(run.returncode,1)
            self.assertEqual(run.stderr,"")
            self.assertNotIn(marker,run.stdout)
            self.assertNotIn("secret-data",run.stdout)
            self.assertNotIn(str(p),run.stdout)
            self.assertEqual(json.loads(run.stdout)["artifacts"][0]["total_distinct_hits"],1)
            env.pop(gate.ROOT_ENV)
            run=subprocess.run([sys.executable,str(HERE/"check_pe_privacy.py"),str(p)],env=env,capture_output=True,text=True)
            self.assertEqual(run.returncode,2)
            self.assertEqual(run.stderr,"")
            self.assertNotIn(str(p),run.stdout)
            self.assertEqual(json.loads(run.stdout)["reason"],"actual_private_roots_required")

    def test_refuse_symlink(self):
        with tempfile.TemporaryDirectory() as tmp:
            p=Path(tmp)/"a";p.write_bytes(pe_fixture())
            q=Path(tmp)/"b"
            try:q.symlink_to(p)
            except OSError:self.skipTest("symlink unavailable")
            with self.assertRaises(gate.InvalidInput):gate.regular_file(q)

if __name__=="__main__":
    unittest.main()
