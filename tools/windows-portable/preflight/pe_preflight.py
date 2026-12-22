#!/usr/bin/env python3
"""Offline metadata-only PE inspection of an independently authenticated public UCRT package.
No executable mapping, installation, extraction to disk, network or private project inputs.
"""
import argparse
import contextlib
import hashlib
import json
from pathlib import Path
import re
import stat
import struct
import subprocess
import tarfile

ROOT_MEMBER='ucrt64/bin/libmpv-2.dll'
DLL=re.compile(r'[A-Za-z0-9._+\-]{1,250}\.dll',re.I)
PACKAGE=re.compile(r'mingw-w64-ucrt-x86_64-[A-Za-z0-9+_.-]+')
VERSION=re.compile(r'[A-Za-z0-9+_.:~\-]+')
# Conservative names only; 'OS candidate' is not a native availability proof.
OS_NAMES=set('kernel32 kernelbase ntdll user32 gdi32 gdi32full advapi32 ole32 oleaut32 shell32 shlwapi ws2_32 winmm bcrypt bcryptprimitives crypt32 secur32 sspicli d3d9 d3d11 d3d12 dxgi dwmapi ucrtbase imm32 setupapi comdlg32 mpr version psapi rpcrt4 winhttp wininet iphlpapi dnsapi cfgmgr32 powrprof propsys avrt ksuser mfplat mfuuid mf mfreadwrite dxva2 hid opengl32 comctl32 winspool dbghelp dwrite normaliz msimg32 userenv wtsapi32 cryptbase ncrypt netapi32 dhcpcsvc rasapi32 mswsock gdiplus wldap32'.split())

def sha_file(path,expected):
    p=Path(path); st=p.lstat()
    if not stat.S_ISREG(st.st_mode) or p.is_symlink() or st.st_size<=0 or not re.fullmatch('[a-f0-9]{64}',expected):raise ValueError('invalid pinned input')
    with p.open('rb') as f:actual=hashlib.file_digest(f,'sha256').hexdigest()
    if actual!=expected:raise ValueError('input digest mismatch')
    return actual

class PE:
    def __init__(self,data):
        self.data=data
        if len(data)<64 or data[:2]!=b'MZ':raise ValueError('not PE data')
        pe=self.u32(0x3c)
        if pe<64 or pe+24>len(data) or data[pe:pe+4]!=b'PE\x00\x00':raise ValueError('invalid PE signature')
        machine=self.u16(pe+4); count=self.u16(pe+6); opt_size=self.u16(pe+20); opt=pe+24
        if machine!=0x8664 or not 1<=count<=96 or opt_size<112 or opt+opt_size+40*count>len(data) or self.u16(opt)!=0x20b:raise ValueError('expected bounded x64 PE32+')
        if not (self.u16(pe+22)&0x2000):raise ValueError('PE is not a DLL')
        self.image_base=self.u64(opt+24);self.headers=self.u32(opt+60)
        if self.headers<opt+opt_size+40*count or self.headers>len(data):raise ValueError('invalid PE header size')
        dirs=self.u32(opt+108)
        if dirs>16 or opt+112+8*dirs>opt+opt_size:raise ValueError('invalid data directory count')
        self.dirs=[(self.u32(opt+112+8*i),self.u32(opt+116+8*i)) for i in range(dirs)]
        self.sections=[]
        for i in range(count):
            at=opt+opt_size+40*i
            virtual_size,rva,raw_size,raw=struct.unpack_from('<IIII',data,at+8)
            if raw_size:
                if raw<self.headers or raw+raw_size>len(data) or rva<self.headers or rva+raw_size>2**32:raise ValueError('section outside backed file')
                self.sections.append((rva,rva+raw_size,raw))
        self.sections.sort()
        if any(a[1]>b[0] for a,b in zip(self.sections,self.sections[1:])):raise ValueError('overlapping file-backed virtual sections')
    def unpack(self,fmt,offset):
        if offset<0 or offset+struct.calcsize(fmt)>len(self.data):raise ValueError('truncated PE data')
        return struct.unpack_from(fmt,self.data,offset)[0]
    def u16(self,x):return self.unpack('<H',x)
    def u32(self,x):return self.unpack('<I',x)
    def u64(self,x):return self.unpack('<Q',x)
    def offset(self,rva,size):
        if rva<=0 or size<=0 or rva+size>2**32:raise ValueError('bad RVA bounds')
        if rva+size<=self.headers:return rva,self.headers-rva
        matches=[(raw+rva-start,end-rva) for start,end,raw in self.sections if start<=rva and rva+size<=end]
        if len(matches)!=1:raise ValueError('RVA not uniquely backed by file')
        return matches[0]
    def dll_name(self,rva):
        off,remaining=self.offset(rva,1)
        buf=self.data[off:off+min(remaining,256)]; end=buf.find(b'\0')
        if end<1:raise ValueError('invalid or unterminated DLL name')
        try:name=buf[:end].decode('ascii')
        except UnicodeDecodeError:raise ValueError('non-ASCII import name') from None
        if not DLL.fullmatch(name):raise ValueError('unexpected DLL import name')
        return name.casefold()
    def imports(self,delay=False):
        index=13 if delay else 1
        if index>=len(self.dirs):return []
        rva,size=self.dirs[index]
        if rva==size==0:return []
        width=32 if delay else 20
        if not rva or size<width or size>16*1024**2:raise ValueError('invalid import directory extent')
        start,_=self.offset(rva,size)
        names=[]
        for i in range(min(size//width,4096)):
            words=struct.unpack_from('<'+'I'*(width//4),self.data,start+width*i)
            if not any(words):return sorted(set(names))
            ptr=words[1] if delay else words[3]
            if delay:
                if words[0] not in (0,1):raise ValueError('unknown delay address mode')
                if words[0]==0:
                    if ptr<self.image_base:raise ValueError('invalid legacy delay VA')
                    ptr-=self.image_base
            names.append(self.dll_name(ptr))
        raise ValueError('unterminated import directory')


def clean_tar_path(name):
    name=name.removeprefix('./')
    if any(c in ('','.', '..') for c in name.split('/')) or '\\' in name or name.startswith('/'):
        raise ValueError('unexpected tar member path')
    return name

@contextlib.contextmanager
def archive(path):
    # zstd data streamed only to Python tar parser; no OS extraction. No shell.
    with open(path,'rb') as f:magic=f.read(4)
    proc=None
    try:
        if magic==b'\x28\xb5\x2f\xfd':
            proc=subprocess.Popen(['/usr/bin/zstd','-dc','--',str(path)],stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
            with tarfile.open(fileobj=proc.stdout,mode='r|') as t:yield t
            # tarfile stops at end marker; drain bounded padding to allow zstd exit.
            tail=proc.stdout.read(1024*1024+1)
            if len(tail)>1024*1024 or any(tail):raise ValueError('unexpected archive trailing data')
            if proc.wait(timeout=10)!=0:raise ValueError('zstd decode failed')
        else:
            with tarfile.open(path,mode='r|*') as t:yield t
    finally:
        if proc is not None:
            if proc.poll() is None:proc.kill();proc.wait()
            proc.stdout.close()


def member_bytes(t,m,limit):
    if not m.isreg() or m.size<=0 or m.size>limit or m.sparse is not None:raise ValueError('expected bounded ordinary regular tar member')
    file=t.extractfile(m)
    if file is None:raise ValueError('member unreadable')
    with file:data=file.read(limit+1)
    if len(data)!=m.size:raise ValueError('member length mismatch')
    return data


def mpv_binary(t):
    result=None; total=0
    for count,m in enumerate(t,1):
        total+=m.size
        if count>100000 or total>2*1024**3:raise ValueError('package archive exceeds limits')
        if m.name.rstrip('/') in ('.',''):continue
        name=clean_tar_path(m.name.rstrip('/'))
        if name.casefold()!=ROOT_MEMBER:continue
        if result is not None or name!=ROOT_MEMBER:raise ValueError('duplicate or case-ambiguous libmpv member')
        result=member_bytes(t,m,128*1024**2)
    if result is None:raise ValueError('expected libmpv member missing')
    return result


def desc_fields(data):
    values={}; key=None; count=0
    for line in data.decode('utf-8','strict').splitlines():
        if line.startswith('%') and line.endswith('%'):
            key=line[1:-1]
            if key in values:raise ValueError('duplicate metadata field')
            values[key]=[];count+=1
            if count>100:raise ValueError('oversized metadata fields')
        elif line and key is not None:values[key].append(line)
    def one(name):
        value=values.get(name,[])
        if len(value)!=1:raise ValueError('missing singleton package identity field')
        return value[0]
    name,version,sha=one('NAME'),one('VERSION'),one('SHA256SUM')
    if not PACKAGE.fullmatch(name) or not VERSION.fullmatch(version) or not re.fullmatch('[a-f0-9]{64}',sha):raise ValueError('invalid package identity fields')
    return {'name':name,'version':version,'archive_sha256':sha}


def files_candidates(t,desired):
    desired=set(desired); hits={k:set() for k in desired}; descriptions={}; seen=set(); total=0
    for count,m in enumerate(t,1):
        total+=m.size
        if count>100000 or total>1024**3:raise ValueError('signed files archive exceeds limits')
        if m.name.rstrip('/') in ('.',''):continue
        name=clean_tar_path(m.name.rstrip('/')); parts=name.split('/')
        if m.isdir() and len(parts)==1:continue
        if len(parts)!=2 or parts[1] not in ('desc','files') or not parts[0].startswith('mingw-w64-ucrt-x86_64-'):raise ValueError('unexpected signed files member')
        package,kind=parts
        if (package,kind) in seen:raise ValueError('duplicate signed metadata entry')
        seen.add((package,kind)); data=member_bytes(t,m,12*1024**2)
        if kind=='desc':
            descriptions[package]=desc_fields(data)
        else:
            text=data.decode('utf-8','strict').splitlines()
            if not text or text[0]!='%FILES%':raise ValueError('missing signed files section')
            for path in text[1:]:
                if not path or path.endswith('/'):continue
                if path.startswith('ucrt64/bin/'):
                    name=path[len('ucrt64/bin/'):]
                    if DLL.fullmatch(name) and name.casefold() in hits:hits[name.casefold()].add(package)
    if any((p,'files') not in seen for p in descriptions) or any(p not in descriptions for p,k in seen if k=='files'):raise ValueError('unpaired signed desc/files entries')
    for key,desc in descriptions.items():
        # Package directory drops the optional epoch; do not infer package name by splitting hyphens.
        if key!=desc['name']+'-'+desc['version'].split(':',1)[-1]:raise ValueError('package directory / signed identity disagreement')
    return {name:[descriptions[p] for p in sorted(packages)] for name,packages in sorted(hits.items())}


def os_candidate(name):
    return name[:-4] in OS_NAMES or name.startswith(('api-ms-win-','ext-ms-win-'))


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    for arg in ('package','package-sig','files-db','files-sig'):
        ap.add_argument('--'+arg,type=Path,required=True);ap.add_argument('--'+arg+'-sha256',required=True)
    a=ap.parse_args()
    pinned={k:sha_file(getattr(a,k),getattr(a,k+'_sha256')) for k in ('package','package_sig','files_db','files_sig')}
    # Hash checking binds to independent caller-provided signature/revocation gate;
    # it is not OpenPGP verification. No unauthorized payload inputs.
    with archive(a.package) as t:data=mpv_binary(t)
    pe=PE(data);normal=pe.imports();delay=pe.imports(True);all_imports=sorted(set(normal+delay))
    with archive(a.files_db) as t:matches=files_candidates(t,all_imports)
    candidates={n:{'os_or_api_candidate':os_candidate(n),'signed_files_owners':matches[n]} for n in all_imports}
    print(json.dumps({'scope':'offline static public PE metadata only; not a runtime or source-license assertion',
        'authenticated_input_digest_pins_checked':pinned,'machine':'x86_64 (0x8664)','member':ROOT_MEMBER,
        'member_sha256':hashlib.sha256(data).hexdigest(),'normal_imports':normal,'delay_imports':delay,
        'candidates':candidates},indent=2,sort_keys=True))
if __name__=='__main__':main()
