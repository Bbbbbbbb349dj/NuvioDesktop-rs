#!/usr/bin/env python3
"""Preparation only. Verify explicitly supplied pinned sidecars; no downloads/execution/publishing."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import struct
import sys
import zipfile

ENGINE_VERSION="0.1.9"
ENGINE_API=3
ENGINE_RELEASE="https://github.com/NuvioMedia/nuvio-engine/releases/tag/v0.1.9"
ENGINE_COMMIT="735b8918a449a7882c8605cf69f1221fdb4e6d54"
ENGINE_ARCHIVE="nuvio-engine-windows-x86_64-0.1.9.zip"
ENGINE_ARCHIVE_SHA="7ed0fe506a077dc620c9c90d5f22c133e6ec65627ffa4af70572348f438ee11f"
ENGINE_DLL_SHA="054d6f2b6a9dda148f71bbad56065320579b1e1a5dc49e4d8951e00bbc21723c"
ENGINE_DLL_SIZE=11903488
USENET_RELEASE="https://github.com/NuvioMedia/nuvio-usenet-engine/releases/tag/usenet-desktop-7aa1cabcf859a259"
USENET_COMMIT="aaaf67ef1fd08db4c8e6202816f7a2d51ae10452"
USENET_FILE="nuvio-usenet-windows-x64.exe"
USENET_SHA="5e475c328efb57213430f89d19da590d105f40e0a8ad0f45dd4abb2c2c19a1f6"
USENET_SIZE=11468288
PREFIX="nuvio-engine-windows-x86_64/"
ENGINE_LICENSES=(
    "NUVIO-ENGINE-LICENSE.txt","THIRD_PARTY_NOTICES.md","LIBTORRENT-LICENSE.txt",
    "LIBTORRENT-COPYING.txt","TRY_SIGNAL-LICENSE.txt","BOOST-LICENSE_1_0.txt",
    "OPENSSL-LICENSE.txt","LLVM-MINGW-LICENSE.txt",
)
ENGINE_MEMBERS={
    "bin/nuvio_engine.dll","lib/libnuvio_engine.dll.a","lib/nuvio_engine.def",
    "include/nuvio_engine/nuvio_engine.h","include/nuvio_engine/export.h",
    "README.md","BUILD-INFO.txt","tools/nuvio_engine_smoke.exe",
    *("licenses/"+n for n in ENGINE_LICENSES),
}
NOTICE_LIMIT=512*1024
ZIP_LIMIT=128*1024*1024
SOURCE_LIMIT=8*1024**3
BASENAME=re.compile(r"[A-Za-z0-9][A-Za-z0-9_.+-]{0,127}\Z",re.ASCII)
DLL=re.compile(r"[A-Za-z0-9][A-Za-z0-9_.+-]{0,123}\.dll\Z",re.I|re.ASCII)
SHA=re.compile(r"[0-9a-f]{64}\Z",re.ASCII)
# Mandatory input identities for independent corresponding-source review.
# An archive digest supplied by a reviewer is NOT proof of its provenance or completeness.
SOURCES={
    "engine-project":("git:"+ENGINE_COMMIT,None),
    "libtorrent-and-exact-submodules":("git:740a0b9aeabe00e762cc0efe4a0f27593db2550b",None),
    "boost":("boost-1.86.0","1bed88e40401b2cb7a1f76d4bab499e352fa4d0c5f31c0dbae64e24d34d7513b"),
    "openssl":("openssl-3.5.7","a8c0d28a529ca480f9f36cf5792e2cd21984552a3c8e4aa11a24aa31aeac98e8"),
    "llvm-mingw-runtime-source-and-notices":("llvm-mingw-20260407-ucrt",None),
    "usenet-project-and-vendored-sources":("git:"+USENET_COMMIT,None),
    "usenet-exact-go-module-source-closure":("go.mod/go.sum:"+USENET_COMMIT,None),
    "usenet-rapidyenc-native-source":("git:480bd7b5896f8b3edecc721d23f1384d767ffe2f",None),
    "usenet-linked-go-and-cgo-runtime-source":("go-1.27.0-windows-amd64",None),
}

class Refused(ValueError): pass
def need(test,reason):
    if not test: raise Refused(reason)

def plain(path):
    p=Path(path)
    need(p.is_absolute(),"nonabsolute-input")
    for item in (p,*p.parents):
        st=item.lstat()
        need(not stat.S_ISLNK(st.st_mode) and not (getattr(st,"st_file_attributes",0)&getattr(stat,"FILE_ATTRIBUTE_REPARSE_POINT",0x400)),
             "redirected-input")
    need(p.resolve(strict=True)==p,"noncanonical-input")
    return p

def file(path,limit):
    p=plain(path)
    need(p.is_file() and 0<p.stat().st_size<=limit,"invalid-input-file")
    return p

def digest(data): return hashlib.sha256(data).hexdigest()
def git_blob(data): return hashlib.sha1(f"blob {len(data)}\0".encode()+data).hexdigest()
def hashfile(path,limit=SOURCE_LIMIT):
    with file(path,limit).open("rb") as f: return hashlib.file_digest(f,"sha256").hexdigest()
def pinned_bytes(path,name,size,sha,limit):
    p=file(path,limit)
    need(p.name==name and (size is None or p.stat().st_size==size),"asset-name-or-size-mismatch")
    data=p.read_bytes()
    need(digest(data)==sha,"asset-digest-mismatch")
    return data

def notice(data,expected=None):
    need(0<len(data)<=NOTICE_LIMIT and b"\0" not in data,"notice-missing-or-invalid")
    try: content=data.decode("utf-8-sig")
    except UnicodeError: raise Refused("notice-not-text") from None
    need(bool(content.strip()),"empty-notice")
    if expected is not None: need(git_blob(data)==expected,"notice-source-digest-mismatch")
    return data

def zip_members(raw,prefix=PREFIX,expected=ENGINE_MEMBERS):
    """No extractall, no links/traversal, exact case-sensitive allowlist only."""
    found={}
    seen=set()
    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
        entries=archive.infolist()
        need(len(entries)==len(expected),"archive-entry-count-mismatch")
        need(sum(i.file_size for i in entries)<=ZIP_LIMIT,"archive-expanded-size-limit")
        for info in entries:
            full=info.filename
            need(full.startswith(prefix) and full==info.orig_filename,"archive-path-mismatch")
            path=full[len(prefix):]
            need(path in expected and path.casefold() not in seen and
                 all(BASENAME.fullmatch(n) and n not in (".","..") for n in PurePosixPath(path).parts)
                 and "\\" not in full and not info.is_dir(),"archive-path-unsafe-or-unexpected")
            mode=info.external_attr>>16
            need(info.create_system==3 and stat.S_ISREG(mode) and not (info.flag_bits&1)
                 and info.compress_type==zipfile.ZIP_DEFLATED,"archive-entry-type-refused")
            seen.add(path.casefold())
            found[path]=info
        need(set(found)==expected,"archive-path-set-mismatch")
        # Only selected binary and notice/build-information files are read.
        selected={p for p in expected if p=="bin/nuvio_engine.dll" or p=="BUILD-INFO.txt" or p.startswith("licenses/")}
        result={}
        for p in selected:
            info=found[p]
            limit=ENGINE_DLL_SIZE if p=="bin/nuvio_engine.dll" else NOTICE_LIMIT
            need(0<info.file_size<=limit,"archive-member-size-limit")
            with archive.open(info) as reader:
                data=reader.read(limit+1)
            need(len(data)==info.file_size,"archive-member-length-mismatch")
            result[p]=data
        return result

def pe_imports(data,dll):
    """Nonexecuting bounded x64 PE32+ import table reader, including delay imports."""
    def unpack(fmt,offset):
        size=struct.calcsize(fmt)
        need(0<=offset<=len(data)-size,"pe-truncated")
        return struct.unpack_from(fmt,data,offset)
    need(len(data)>=256 and data[:2]==b"MZ","pe-not-mz")
    pe,=unpack("<I",0x3c)
    need(64<=pe<=len(data)-24 and data[pe:pe+4]==b"PE\0\0","pe-signature")
    machine,count,_,_,_,opt_size,flags=unpack("<HHIIIHH",pe+4)
    need(machine==0x8664 and 1<=count<=96 and bool(flags&0x2000)==dll and bool(flags&2),"pe-machine-or-kind")
    opt=pe+24
    need(112<=opt_size<=512 and opt+opt_size+40*count<=len(data),"pe-optional-header")
    magic,=unpack("<H",opt)
    need(magic==0x20b,"pe-not-pe32-plus")
    dirs,=unpack("<I",opt+108)
    need(2<=dirs<=16 and 112+8*dirs<=opt_size,"pe-directory-count")
    sections=[]
    for i in range(count):
        o=opt+opt_size+40*i
        virtual,va,rawsize,raw=unpack("<IIII",o+8)
        if rawsize:
            need(raw<=len(data)-rawsize and va>0 and va+max(virtual,rawsize)<2**32,"pe-section-range")
            sections.append((va,rawsize,raw))
    def rva(addr,length):
        matches=[raw+addr-va for va,n,raw in sections if addr>=va and addr+length<=va+n]
        need(len(matches)==1,"pe-rva-unmapped-or-ambiguous")
        return matches[0]
    def dll_name(addr):
        off=rva(addr,1)
        # Name must be bounded by a file-backed section, not arbitrary EOF.
        candidates=[raw+n for va,n,raw in sections if va<=addr<va+n]
        end=data.find(b"\0",off,min(off+128,candidates[0]))
        need(end>off,"pe-import-name-unbounded")
        try: name=data[off:end].decode("ascii").lower()
        except UnicodeError: raise Refused("pe-import-name-invalid") from None
        need(DLL.fullmatch(name) is not None,"pe-import-name-invalid")
        return name
    result=set()
    for index,stride,name_index in ((1,20,3),(13,32,1)):
        if index>=dirs:continue
        addr,n=unpack("<II",opt+112+8*index)
        if addr==n==0:continue
        need(addr>0 and stride<=n<=65536,"pe-import-table-size")
        off=rva(addr,n)
        ended=False
        for delta in range(0,n-stride+1,stride):
            fields=unpack("<"+"I"*(stride//4),off+delta)
            if not any(fields):ended=True;break
            if index==13:
                # Reject old VA-mode delay imports rather than silently ignoring them.
                need(fields[0]==1,"pe-delay-import-not-rva")
            result.add(dll_name(fields[name_index]))
            need(len(result)<=256,"pe-import-limit")
        need(ended,"pe-import-table-no-terminator")
    need(bool(result),"pe-no-import-roots")
    return sorted(result)

# Exact release verifier policy from the pinned upstream source:
# scripts/verify-windows-package-in-container.sh:94-107.
ENGINE_INBOX=re.compile(r"(?:api-ms-win-crt-[a-z0-9-]+|advapi32|bcrypt|crypt32|iphlpapi|kernel32|mswsock|ntdll|ole32|shell32|user32|ws2_32)\.dll\Z",re.ASCII)
ENGINE_REQUIRED={"bcrypt.dll","crypt32.dll","ws2_32.dll"}

def engine_imports(binary):
    imports=pe_imports(binary,True)
    need(all(ENGINE_INBOX.fullmatch(name) for name in imports) and ENGINE_REQUIRED.issubset(imports),
         "engine-import-policy-mismatch")
    return imports

def engine(raw):
    parts=zip_members(raw)
    binary=parts["bin/nuvio_engine.dll"]
    need(len(binary)==ENGINE_DLL_SIZE and digest(binary)==ENGINE_DLL_SHA,"inner-dll-pin-mismatch")
    build=notice(parts["BUILD-INFO.txt"]).decode("utf-8-sig")
    for line in ("Nuvio Engine: "+ENGINE_VERSION,"Target: Windows x86_64","Runtime: UCRT",
                 "Libtorrent: 2.0.12 commit 740a0b9aeabe00e762cc0efe4a0f27593db2550b"):
        need(line in build.splitlines(),"engine-build-identity-mismatch")
    notices={}
    pinned={"NUVIO-ENGINE-LICENSE.txt":"e72bfddabc15be5718a7cc061ac10e47741d8219",
            "THIRD_PARTY_NOTICES.md":"379c4f1a8526a074be344fdffedd3caf1263a6c5"}
    for n in ENGINE_LICENSES:
        notices[n]=notice(parts["licenses/"+n],pinned.get(n))
    notices["BUILD-INFO.txt"]=parts["BUILD-INFO.txt"]
    return binary,notices

def usenet_notices(root,pins):
    root=plain(root)
    need(root.is_dir(),"notice-root-not-directory")
    result={}
    for rel,expected in pins.items():
        p=PurePosixPath(rel)
        need(not p.is_absolute() and all(BASENAME.fullmatch(x) and x not in (".","..") for x in p.parts),"notice-path-unsafe")
        result[rel]=notice(file(root/Path(*p.parts),NOTICE_LIMIT).read_bytes(),expected)
    return result

def source_evidence(root,manifest):
    """Verify local source-evidence bytes; cannot establish completeness/provenance of source review."""
    root=plain(root)
    need(root.is_dir() and type(manifest) is dict and set(manifest)==set(SOURCES),"source-evidence-incomplete")
    output={}
    names=set()
    for key,(pin,fixed_sha) in SOURCES.items():
        row=manifest[key]
        need(type(row) is dict and set(row)=={"file","pin","sha256"} and row["pin"]==pin,"source-evidence-pin-mismatch")
        name,sha=row["file"],row["sha256"]
        need(type(name) is str and BASENAME.fullmatch(name) is not None and name.casefold() not in names and
             type(sha) is str and SHA.fullmatch(sha) is not None,"source-evidence-invalid")
        need(fixed_sha is None or sha==fixed_sha,"source-evidence-archive-pin-mismatch")
        p=file(root/name,SOURCE_LIMIT)
        need(hashfile(p)==sha,"source-evidence-local-digest-mismatch")
        names.add(name.casefold())
        output[key]={"file":name,"pin":pin,"sha256":sha,"bytes":p.stat().st_size}
    return output

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-zip",type=Path,required=True)
    parser.add_argument("--usenet-exe",type=Path,required=True)
    parser.add_argument("--usenet-notices",type=Path,required=True)
    parser.add_argument("--source-root",type=Path,required=True)
    parser.add_argument("--source-evidence-json",type=Path,required=True)
    parser.add_argument("--output",type=Path,required=True)
    args=parser.parse_args()
    need(os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
         and os.environ.get("RUNNER_OS")=="Windows" and os.environ.get("GITHUB_REPOSITORY")=="haaihond/nuvio-gpui",
         "requires-disposable-dedicated-windows-runner")
    runner_temp=plain(Path(os.environ["RUNNER_TEMP"]))
    need(args.output.is_absolute() and args.output.parent.is_relative_to(runner_temp),"output-outside-runner")
    pinned_notices=json.loads(Path(__file__).with_name("usenet-notice-pins.json").read_text())
    e,notices=engine(pinned_bytes(args.engine_zip,ENGINE_ARCHIVE,None,ENGINE_ARCHIVE_SHA,ZIP_LIMIT))
    u=pinned_bytes(args.usenet_exe,USENET_FILE,USENET_SIZE,USENET_SHA,USENET_SIZE)
    un=usenet_notices(args.usenet_notices,pinned_notices)
    evidence=source_evidence(args.source_root,json.loads(file(args.source_evidence_json,NOTICE_LIMIT).read_text()))
    roots=[
        {"basename":"nuvio_engine.dll","kind":"dll","machine":"x86_64","size":len(e),"sha256":digest(e),
         "release":ENGINE_RELEASE,"source_commit":ENGINE_COMMIT,"expected_api":ENGINE_API,"imports":engine_imports(e),"upstream_inbox_allowlist":ENGINE_INBOX.pattern},
        {"basename":"nuvio-usenet.exe","kind":"exe","machine":"x86_64","size":len(u),"sha256":digest(u),
         "release":USENET_RELEASE,"source_commit":USENET_COMMIT,"imports":pe_imports(u,False)},
    ]
    notices_payload={"engine/"+name:data for name,data in notices.items()}|{"usenet/"+name:data for name,data in un.items()}
    manifest={"schema":1,"scope":"explicit staged PE roots and notice identity only","redistribution_ready":False,
              "native_tested":False,"source_review_required":True,"complete_pe_closure_review_required":True,"roots":roots,
              "file_allowlist":[r["basename"] for r in roots],
              "notice_allowlist":[{"path":"notices/"+n,"sha256":digest(data),"bytes":len(data)} for n,data in sorted(notices_payload.items())],
              "source_evidence":evidence,"ordinary_local_playback_requires_sidecars":False}
    # All verification completed before first output. Never overwrite or use
    # the real app install directory: caller supplies a new private directory.
    parent=plain(args.output.parent)
    need(parent.is_dir() and args.output.is_absolute() and BASENAME.fullmatch(args.output.name) is not None
         and not args.output.exists() and not args.output.is_symlink(),"output-not-new-private-child")
    args.output.mkdir()
    for name,data in (("nuvio_engine.dll",e),("nuvio-usenet.exe",u)):
        (args.output/name).write_bytes(data)
    for name,data in notices_payload.items():
        p=args.output/"notices"/name;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(data)
    (args.output/"sidecars-manifest.json").write_text(json.dumps(manifest,indent=2,sort_keys=True)+"\n")
    print("Pinned sidecars staged and explicit PE roots recorded. Redistribution/native readiness still requires independent review.")

if __name__=="__main__":
    try:main()
    except Refused as exc:
        print("Sidecar preparation refused: "+str(exc),file=sys.stderr);sys.exit(2)
    except (OSError,ValueError,TypeError,KeyError,zipfile.BadZipFile,struct.error):
        print("Sidecar preparation refused: invalid or unavailable local input",file=sys.stderr);sys.exit(2)
