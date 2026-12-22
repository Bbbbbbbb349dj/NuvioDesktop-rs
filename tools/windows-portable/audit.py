"""Audit a local Windows PE closure. Never stage, install, execute or distribute DLLs."""
import hashlib
import importlib.util
import os
from pathlib import Path, PurePosixPath
import re
import stat
import subprocess

NAME = re.compile(r"mingw-w64-ucrt-x86_64-[a-zA-Z0-9+_.-]+")
VERSION = re.compile(r"[A-Za-z0-9+_.:~\-]+")
NOTICE = re.compile(r"(?:copying|copyright|license|licence|notice)(?:[._\-].*|[0-9].*)?",re.I)
MAX_FILES = 512
MAX_BYTES = 512 * 1024 * 1024

class AuditBlocked(ValueError):
    pass

def require(condition, reason):
    if not condition: raise AuditBlocked(reason)

def plain(path):
    """Refuse symlinks/junctions anywhere in this explicit path; no directory traversal."""
    p=Path(path)
    require(p.is_absolute(), "nonabsolute-path")
    for item in (p, *p.parents):
        st=os.lstat(item)
        require(not stat.S_ISLNK(st.st_mode) and not
                (getattr(st,"st_file_attributes",0)&getattr(stat,"FILE_ATTRIBUTE_REPARSE_POINT",0x400)),
                "reparse-point")
    require(p.resolve(strict=True)==p, "unexpected-canonical-path")
    return p

def file(path):
    p=plain(path)
    require(p.is_file() and 0<p.stat().st_size<=MAX_BYTES,"invalid-file")
    return p

def sha(path):
    with file(path).open("rb") as f: return hashlib.file_digest(f,"sha256").hexdigest()

class Msys:
    """Read-only operations on an explicitly provided authenticated isolated prefix.

    Subclasses supply base, bin, runtime, cache, and the scrubbed subprocess env.
    This module has no default global install and does not download anything.
    """
    def run(self,tool,*args,raw=False):
        require(tool in {"pacman","gpg","bsdtar"},"unexpected-tool")
        exe=file(self.bin/(tool+".exe"))
        r=subprocess.run([str(exe),*args],env=self.env,stdout=subprocess.PIPE,
                         stderr=subprocess.PIPE,timeout=90,check=False)
        require(r.returncode==0,"package-command-failed")
        require(len(r.stdout)<=MAX_BYTES,"package-read-too-large")
        return r.stdout if raw else r.stdout.decode("utf-8","strict")
    def pacman(self,*args): return self.run("pacman",*args)
    def posix(self,path):
        return "/"+file(path).relative_to(self.base).as_posix()
    def owner(self,path):
        out=self.pacman("-Qoq","--",self.posix(path)).strip()
        require(NAME.fullmatch(out) is not None,"missing-or-nonucrt-owner")
        return out
    def package(self,owner):
        vals=self.pacman("-Q","--",owner).strip().split()
        require(len(vals)==2 and vals[0]==owner and VERSION.fullmatch(vals[1]),"bad-installed-package")
        info=self.pacman("-Qi","--",owner)
        verified=[line.split(":",1)[1].strip() for line in info.splitlines()
                  if line.split(":",1)[0].strip()=="Validated By" and ":" in line]
        require(verified==["Signature"],"no-installed-signature-validation-record")
        self.pacman("-Qkk","--",owner)
        refs=self.pacman("-Qlq","--",owner).splitlines()
        require(len(refs)<=50000 and len(set(refs))==len(refs),"invalid-package-file-list")
        return vals[1], refs
    def archive(self,owner,version):
        matches=[]
        # Only this exact package's already cached archives; never download or query the network.
        for candidate in sorted(self.cache.glob(owner+"-*.pkg.tar.zst")):
            path=file(candidate)
            metadata=self.pacman("-Qp","--",self.posix(path)).strip().split()
            if metadata==[owner,version]: matches.append(path)
        require(len(matches)==1,"exact-cached-package-missing-or-ambiguous")
        archive=matches[0]
        signature_path=archive.with_name(archive.name+".sig")
        require(signature_path.is_file(),"cached-detached-signature-missing")
        signature=file(signature_path)
        status=self.run("gpg","--no-options","--homedir","/etc/pacman.d/gnupg","--batch",
                        "--no-auto-key-retrieve","--no-auto-check-trustdb","--status-fd","1",
                        "--verify",self.posix(signature),self.posix(archive))
        markers=[line.split()[1] for line in status.splitlines()
                 if line.startswith("[GNUPG:] ") and len(line.split())>=2]
        require(markers.count("VALIDSIG")==1 and
                sum(markers.count(m) for m in ("TRUST_FULLY","TRUST_ULTIMATE"))==1 and
                not set(markers)&{"BADSIG","ERRSIG","REVKEYSIG","EXPKEYSIG","EXPSIG","KEYEXPIRED","SIGEXPIRED","NO_PUBKEY"},
                "cached-signature-not-established-as-trusted")
        return archive
    def bytes_match(self,path,member,archive):
        p=file(path)
        require(member.startswith("/ucrt64/") and
                ".." not in PurePosixPath(member).parts and
                re.fullmatch(r"/ucrt64/[A-Za-z0-9+_./ -]+",member),"unsafe-archive-member")
        data=self.run("bsdtar","-xOf",self.posix(archive),member[1:],raw=True)
        digest=hashlib.sha256(data).hexdigest()
        require(len(data)==p.stat().st_size and digest==sha(p),"installed-byte-mismatch")
        return digest

def identify_reference(refs,member):
    hits=[p for p in refs if p.casefold()==member.casefold()]
    require(len(hits)==1,"file-owner-list-mismatch")
    return hits[0]

def notices(refs,owner):
    result=[]
    for ref in refs:
        if ref.endswith("/"): continue
        p=PurePosixPath(ref)
        if ref.startswith("/ucrt64/share/licenses/") or (
            ref.startswith("/ucrt64/share/doc/") and NOTICE.fullmatch(p.name)
        ):
            require(".." not in p.parts and re.fullmatch(r"/ucrt64/[A-Za-z0-9+_./ -]+",ref),
                    "unsafe-license-path")
            result.append(ref)
    return sorted(set(result))

def load_validator(script,expected):
    require(sha(script)==expected,"packaging-script-hash-mismatch")
    spec=importlib.util.spec_from_file_location("project_package_native",script)
    require(spec is not None and spec.loader is not None,"packaging-loader-failed")
    m=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m
