"""Synthetic static metadata only; no real sidecars or executable code."""
import importlib.util
import io
import pathlib
import stat
import struct
import unittest
import zipfile
spec=importlib.util.spec_from_file_location('prepare',pathlib.Path(__file__).with_name('prepare.py'))
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)

def zipbytes(rows):
    out=io.BytesIO()
    with zipfile.ZipFile(out,'w') as archive:
        for name,value,mode in rows:
            info=zipfile.ZipInfo(name)
            info.create_system=3
            info.external_attr=mode<<16
            info.compress_type=zipfile.ZIP_DEFLATED
            archive.writestr(info,value)
    return out.getvalue()

def pe(*,dll=True,machine=0x8664,delay=True,name=b'kernel32.dll\0'):
    # Header/table-only inert bytes, no instructions/sections executable.
    data=bytearray(1024)
    data[:2]=b'MZ';struct.pack_into('<I',data,0x3c,0x80)
    data[0x80:0x84]=b'PE\0\0'
    struct.pack_into('<HHIIIHH',data,0x84,machine,1,0,0,0,240,2|(0x2000 if dll else 0))
    opt=0x98
    struct.pack_into('<H',data,opt,0x20b)
    struct.pack_into('<I',data,opt+108,16)
    struct.pack_into('<II',data,opt+112+8,0x1000,40)
    if delay:struct.pack_into('<II',data,opt+112+13*8,0x1060,64)
    sect=opt+240
    struct.pack_into('<IIII',data,sect+8,512,0x1000,512,512)
    struct.pack_into('<IIIII',data,512,1,0,0,0x1040,0)
    data[576:576+len(name)]=name
    if delay:
        struct.pack_into('<IIIIIIII',data,608,1,0x10c0,0,0,0,0,0,0)
        data[704:715]=b'USER32.DLL\0'
    return bytes(data)

class Tests(unittest.TestCase):
    def test_exact_engine_zip_subset(self):
        raw=zipbytes([('root/bin/nuvio_engine.dll',b'fixture',stat.S_IFREG|0o644),
                      ('root/licenses/a.txt',b'license',stat.S_IFREG|0o644)])
        out=m.zip_members(raw,'root/',{'bin/nuvio_engine.dll','licenses/a.txt'})
        self.assertEqual(out['bin/nuvio_engine.dll'],b'fixture')
    def test_traversal(self):
        for bad in ['root/../evil','root/bin\\evil','root/C:foo','/root/bin/nuvio_engine.dll']:
            raw=zipbytes([(bad,b'x',stat.S_IFREG|0o644)])
            with self.assertRaises(m.Refused):m.zip_members(raw,'root/',{'bin/nuvio_engine.dll'})
    def test_symlink_and_duplicate(self):
        raw=zipbytes([('root/bin/nuvio_engine.dll',b'x',stat.S_IFLNK|0o777)])
        with self.assertRaises(m.Refused):m.zip_members(raw,'root/',{'bin/nuvio_engine.dll'})
        raw=zipbytes([('root/bin/nuvio_engine.dll',b'x',stat.S_IFREG|0o644),
                      ('root/BIN/NUVIO_ENGINE.DLL',b'y',stat.S_IFREG|0o644)])
        with self.assertRaises(m.Refused):m.zip_members(raw,'root/',{'bin/nuvio_engine.dll','BIN/NUVIO_ENGINE.DLL'})
    def test_missing_notice(self):
        raw=zipbytes([('root/bin/nuvio_engine.dll',b'x',stat.S_IFREG|0o644)])
        with self.assertRaises(m.Refused):m.zip_members(raw,'root/',{'bin/nuvio_engine.dll','licenses/a.txt'})
    def test_notice_hash_and_text(self):
        b=b'local synthetic notice'
        self.assertEqual(m.notice(b,m.git_blob(b)),b)
        for data,pin in [(b,'0'*40),(b'',None),(b'a\0',None)]:
            with self.assertRaises(m.Refused):m.notice(data,pin)
    def test_pe_imports_and_delay(self):
        self.assertEqual(m.pe_imports(pe(),True),['kernel32.dll','user32.dll'])
        self.assertEqual(m.pe_imports(pe(dll=False,delay=False),False),['kernel32.dll'])
    def test_pe_wrong_machine_or_kind(self):
        for b,want in [(pe(machine=0x14c),True),(pe(dll=False),True),(pe(),False)]:
            with self.assertRaises(m.Refused):m.pe_imports(b,want)
    def test_pe_import_bad_path_or_unterminated(self):
        for name in [b'../evil.dll\0', b'bad:foo.dll\0', b'x'*128]:
            with self.assertRaises(m.Refused):m.pe_imports(pe(delay=False,name=name),True)
    def test_pe_old_delay_va_refused(self):
        b=bytearray(pe());struct.pack_into('<I',b,608,0)
        with self.assertRaises(m.Refused):m.pe_imports(bytes(b),True)
    def test_incomplete_source_evidence(self):
        # Validate manifest check without touching arbitrary data: this path is
        # only the source-only test directory, and incomplete input is refused.
        with self.assertRaises(m.Refused):m.source_evidence(pathlib.Path(__file__).resolve().parent,{})
if __name__=='__main__':unittest.main()
