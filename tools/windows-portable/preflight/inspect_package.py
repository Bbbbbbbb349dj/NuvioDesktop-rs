#!/usr/bin/env python3
"""One separately approved public package; metadata-only static inspection.
Never downloads, extracts DLLs to disk, loads, installs, distributes or executes them.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile
from pe_preflight import archive, clean_tar_path, member_bytes, PE, sha_file, DLL, PACKAGE, VERSION
HEX64=re.compile('[a-f0-9]{64}')
FPR=re.compile('[A-F0-9]{40,64}')


def parse_kv(data):
    fields={}
    for line in data.decode('utf-8','strict').splitlines():
        if not line or line.startswith('#'):continue
        key,sep,value=line.partition(' = ')
        if not sep or not re.fullmatch('[a-zA-Z0-9_]+',key) or not value:raise ValueError('malformed package build metadata')
        fields.setdefault(key,[]).append(value)
    return fields


def single(fields,key):
    values=fields.get(key,[])
    if len(values)!=1:raise ValueError('missing or duplicate package metadata field')
    return values[0]


def identity(pkgdata,builddata,approval):
    pkg=parse_kv(pkgdata);build=parse_kv(builddata)
    name=single(pkg,'pkgname'); version=single(pkg,'pkgver'); arch=single(pkg,'arch')
    if (name,version)!=(approval['name'],approval['version']) or not PACKAGE.fullmatch(name) or not VERSION.fullmatch(version) or arch not in ('any','x86_64'):raise ValueError('package metadata identity mismatch')
    if (single(build,'pkgname'),single(build,'pkgver'),single(build,'pkgarch'))!=(name,version,arch):raise ValueError('BUILDINFO package identity mismatch')
    if single(build,'format') not in ('1','2'):raise ValueError('unknown BUILDINFO format')
    recipe=single(build,'pkgbuild_sha256sum')
    if not HEX64.fullmatch(recipe):raise ValueError('missing exact build recipe SHA')
    base=single(build,'pkgbase')
    if not re.fullmatch('[A-Za-z0-9+_.-]+',base):raise ValueError('invalid package base')
    # Retain only public UCRT build dependency package/version records. Never
    # emit packager identity, build host/path, environment or raw metadata.
    installed=[]
    for row in build.get('installed',[]):
        if row.startswith('mingw-w64-ucrt-x86_64-'):
            if not re.fullmatch(r'[A-Za-z0-9+_.:~\-]{1,250}-(?:any|x86_64)',row):raise ValueError('malformed installed build dependency')
            installed.append(row)
    if len(installed)!=len(set(installed)) or len(installed)>10000:raise ValueError('ambiguous build dependency list')
    return {'name':name,'version':version,'architecture':arch,'pkgbase':base,
            'pkgbuild_sha256sum':recipe,'installed_ucrt_records':sorted(installed)}


def requested_members(t,approval):
    requested=approval['requested_dlls']
    if len(requested)>256 or len({n.casefold() for n in requested})!=len(requested) or any(not DLL.fullmatch(n) or n!=n.casefold() for n in requested):raise ValueError('invalid requested DLL allowlist')
    expected={'.PKGINFO','.BUILDINFO',*(f'ucrt64/bin/{n}' for n in requested)}
    metadata_bytes={}; rows={}; seen=set(); total=0
    for count,member in enumerate(t,1):
        total+=member.size
        if count>100000 or total>2*1024**3:raise ValueError('package archive exceeds bound')
        if member.name.rstrip('/') in ('.',''):continue
        path=clean_tar_path(member.name.rstrip('/'))
        if path in ('.PKGINFO','.BUILDINFO'): key=path
        elif path.startswith('ucrt64/bin/'):key=path.casefold()
        else:continue
        if key not in expected:continue
        if key in seen:raise ValueError('ambiguous requested package member')
        seen.add(key)
        cap=2*1024**2 if key.startswith('.') else 128*1024**2
        # All actual read bytes are explicitly approved ordinary regular members.
        blob=member_bytes(t,member,cap)
        if key.startswith('.'):metadata_bytes[key]=blob
        else:
            p=PE(blob)
            rows[key[len('ucrt64/bin/'):]]={'sha256':hashlib.sha256(blob).hexdigest(),'machine':'x86_64','normal_imports':p.imports(),'delay_imports':p.imports(True)}
            del p,blob # keep only metadata; one DLL at a time
    if seen!=expected:raise ValueError('missing approved package member')
    metadata=identity(metadata_bytes['.PKGINFO'],metadata_bytes['.BUILDINFO'],approval)
    return metadata,rows


def validate_approval(a):
    required={'scope','name','version','archive_filename','archive_sha256','signature_sha256','requested_dlls','signer_key_sha256','signing_fingerprint','primary_fingerprint','keyring_commit','revocations_sha256'}
    if set(a)!=required or a['scope']!='public developer static metadata only':raise ValueError('invalid narrow approval record')
    if not PACKAGE.fullmatch(a['name']) or not VERSION.fullmatch(a['version']):raise ValueError('unexpected package identity')
    if not re.fullmatch(r'[A-Za-z0-9+_.~\-]+\.pkg\.tar\.zst',a['archive_filename']) or not a['archive_filename'].startswith(a['name']+'-'):raise ValueError('invalid package archive name')
    if any(not HEX64.fullmatch(a[k]) for k in ('archive_sha256','signature_sha256','signer_key_sha256','revocations_sha256')):raise ValueError('missing pinned digest')
    if not re.fullmatch('[a-f0-9]{40}',a['keyring_commit']) or any(not FPR.fullmatch(a[k]) for k in ('signing_fingerprint','primary_fingerprint')):raise ValueError('missing authenticated current signer identity')
    if not isinstance(a['requested_dlls'],list) or any(not isinstance(n,str) for n in a['requested_dlls']):raise ValueError('invalid explicit DLL list')


def check_status(status,a):
    lines=[line.split() for line in status.splitlines() if line.startswith('[GNUPG:] ')]
    bad={'BADSIG','ERRSIG','REVKEYSIG','EXPKEYSIG','EXPSIG','KEYEXPIRED','SIGEXPIRED','NO_PUBKEY','NODATA','FAILURE'}
    valid=[line for line in lines if len(line)>1 and line[1]=='VALIDSIG']
    if len(valid)!=1 or len(valid[0])<12 or valid[0][2]!=a['signing_fingerprint'] or valid[0][-1]!=a['primary_fingerprint'] or any(len(l)<2 or l[1] in bad for l in lines):raise ValueError('exact authenticated signer did not validate package')


def verify_signature(package,signature,key,approval):
    # Approval is a separate pinned trust receipt from the current signed active
    # keyring/revocation review. This tool cannot authenticate that receipt merely
    # because it exists; its digest must be supplied by an authorized coordinator.
    with tempfile.TemporaryDirectory(prefix='public-package-verify-') as scratch:
        root=Path(scratch);home=root/'gnupg';home.mkdir(mode=0o700);ring=root/'public.gpg'
        prefix=['/usr/bin/gpg','--no-options','--homedir',str(home),'--batch','--no-autostart']
        subprocess.run(prefix+['--dearmor','--output',str(ring),str(key)],check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=20)
        done=subprocess.run(prefix+['--no-default-keyring','--no-auto-key-retrieve','--keyring',str(ring),'--status-fd','1','--verify',str(signature),str(package)],capture_output=True,check=True,text=True,timeout=30)
        check_status(done.stdout,approval)


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--approval',type=Path,required=True);ap.add_argument('--approval-sha256',required=True)
    ap.add_argument('--package',type=Path,required=True);ap.add_argument('--signature',type=Path,required=True);ap.add_argument('--signer-key',type=Path,required=True)
    a=ap.parse_args();sha_file(a.approval,a.approval_sha256)
    approval=json.loads(a.approval.read_text());validate_approval(approval)
    sha_file(a.package,approval['archive_sha256']);sha_file(a.signature,approval['signature_sha256']);sha_file(a.signer_key,approval['signer_key_sha256'])
    verify_signature(a.package,a.signature,a.signer_key,approval)
    with archive(a.package) as t:meta,dlls=requested_members(t,approval)
    print(json.dumps({'scope':'public developer static metadata only','approval_sha256':a.approval_sha256,
                      'archive_sha256':approval['archive_sha256'],'signature_sha256':approval['signature_sha256'],
                      'signing_fingerprint':approval['signing_fingerprint'],'primary_fingerprint':approval['primary_fingerprint'],
                      'keyring_commit':approval['keyring_commit'],'revocations_sha256':approval['revocations_sha256'],
                      'signature_validated':True,'identity':meta,'dlls':dlls},sort_keys=True,indent=2))
if __name__=='__main__':main()
