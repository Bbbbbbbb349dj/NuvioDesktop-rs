#!/usr/bin/env python3
"""Synthetic runtime test input: strict flat ZIP extraction + generated local AVI.
No external libraries or network; the archive digest is supplied by its approved producer.
"""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import stat
import struct
import zipfile

_DLL=re.compile(r'[A-Za-z0-9._+-]+\.dll',re.I)
_DOC={"LICENSE.txt","RuntimeNotices.txt","runtime-files.json","SOURCE-AND-RUNTIME-MANIFEST.json"}

def sha(path):
    with open(path,'rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def valid_name(n):
    p=PurePosixPath(n)
    if n.split('.',1)[0].upper() in {'CON','PRN','AUX','NUL',*(f'COM{i}' for i in range(1,10)),*(f'LPT{i}' for i in range(1,10))}: return False
    return len(p.parts)==1 and p.name==n and (n=='nuvio-gpui.exe' or _DLL.fullmatch(n) or n in _DOC)

def prepare(archive,digest,output,expected):
    if not re.fullmatch('[a-f0-9]{64}',digest) or sha(archive)!=digest: raise ValueError('archive digest mismatch')
    if output.exists() or output.is_symlink(): raise ValueError('destination already exists')
    if not isinstance(expected,dict) or not _DOC.issubset(expected) or not {"nuvio-gpui.exe","libmpv-2.dll"}.issubset(expected) or any(
        not valid_name(n) or not re.fullmatch("[a-f0-9]{64}",h) for n,h in expected.items()):
        raise ValueError("missing or invalid reviewed exact file manifest")
    with zipfile.ZipFile(archive) as z:
        names={}; total=0
        for member in z.infolist():
            mode=(member.external_attr>>16)&0o170000
            if not valid_name(member.filename) or member.filename.casefold() in names or member.is_dir() or mode not in (0,stat.S_IFREG) or member.flag_bits&1:
                raise ValueError('invalid flat package entry')
            if not 0<member.file_size<=512*1024*1024: raise ValueError('invalid package entry size')
            total+=member.file_size; names[member.filename.casefold()]=member
        if total>2*1024*1024*1024 or len(names)>1024: raise ValueError('package exceeds limits')
        if set(item.filename for item in names.values()) != set(expected): raise ValueError('ZIP names differ from exact reviewed file list')
        output.mkdir()
        for item in names.values():
            dst=output/item.filename
            with z.open(item) as source, dst.open('xb') as sink:
                remaining=item.file_size
                while remaining:
                    data=source.read(min(remaining,1024*1024))
                    if not data:raise ValueError('short ZIP entry')
                    sink.write(data);remaining-=len(data)
                if source.read(1):raise ValueError('long ZIP entry')
            if sha(dst)!=expected[item.filename]:raise ValueError('extracted SHA mismatch')
    if set(p.name for p in output.iterdir())!=set(expected):raise ValueError('unexpected extracted entries')
    return {n:sha(output/n) for n in expected}

def chunk(kind,data): return kind+struct.pack('<I',len(data))+data+(b'\0' if len(data)%2 else b'')
def lst(kind,data): return chunk(b'LIST',kind+data)

def generate(path,seconds=60):
    # Genuine AVI raw BI_RGB BGR24, 160x90, 6 fps. Alternate half-colors each
    # second; no FFmpeg/codec install required on runtime runner to generate it.
    w,h,fps=160,90,6; n=seconds*fps; size=w*h*3
    avih=struct.pack('<14I',1_000_000//fps,size*fps,0,0x10,n,0,1,size,w,h,0,0,0,0)
    strh=struct.pack('<4s4sIHHIIIIIIIIhhhh',b'vids',b'DIB ',0,0,0,0,1,fps,0,n,size,0xffffffff,0,0,0,w,h)
    strf=struct.pack('<IiiHHIIiiII',40,w,h,1,24,0,size,0,0,0,0)
    hdr=lst(b'hdrl',chunk(b'avih',avih)+lst(b'strl',chunk(b'strh',strh)+chunk(b'strf',strf)))
    rb=(bytes((0,0,255))*(w//2)+bytes((255,0,0))*(w//2))*h
    br=(bytes((255,0,0))*(w//2)+bytes((0,0,255))*(w//2))*h
    packet_size=8+size; movi_size=4+n*packet_size; index_size=n*16
    riff_size=4+len(hdr)+8+movi_size+8+index_size
    with path.open('xb') as f:
        f.write(b'RIFF'+struct.pack('<I',riff_size)+b'AVI '+hdr+b'LIST'+struct.pack('<I',movi_size)+b'movi')
        for i in range(n): f.write(chunk(b'00db', rb if (i//fps)%2==0 else br))
        f.write(b'idx1'+struct.pack('<I',index_size))
        for i in range(n): f.write(struct.pack('<4sIII',b'00db',0x10,4+i*packet_size,size))
