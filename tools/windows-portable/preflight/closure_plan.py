#!/usr/bin/env python3
"""Deterministic offline candidate closure planner. Never fetches a package.
Output is a proposed smallest inspection frontier, not a build/download authorization.
"""
import argparse
import json
from pathlib import Path
from collections import defaultdict,deque
from pe_preflight import archive,files_candidates,sha_file,os_candidate,DLL,PACKAGE,VERSION

# Additional explicit Windows system DLL candidates; native availability still
# requires the eventual clean runtime test. Microsoft SDK API library ownership:
# https://learn.microsoft.com/en-us/windows/win32/api/shellscalingapi/nf-shellscalingapi-getdpiformonitor
# https://learn.microsoft.com/en-us/windows/win32/api/uxtheme/nf-uxtheme-openthemedata
EXTRA_OS={'shcore.dll','uxtheme.dll'}
MAX_DLLS=1024
MAX_PACKAGES=256


def installed_identities(rows):
    # PKGBUILD pkgver cannot contain hyphens (the packaging separator). Split
    # exactly three rightmost delimiters into name, pkgver, pkgrel, arch.
    parsed=defaultdict(set)
    for row in rows:
        fields=row.rsplit('-',3)
        if len(fields)!=4:raise ValueError('invalid BUILDINFO installed identity')
        name,version,release,arch=fields
        if not PACKAGE.fullmatch(name) or not VERSION.fullmatch(version+'-'+release) or arch not in ('any','x86_64') or '-' in version or '-' in release:raise ValueError('invalid BUILDINFO installed identity')
        parsed[name].add((version+'-'+release,arch))
    return parsed


def select(name,candidates,build):
    """Use exact package version records, never choose provider by name/order."""
    if os_candidate(name) or name in EXTRA_OS:
        return {'state':'os_or_api_candidate','alternatives':candidates}
    if not candidates:return {'state':'unresolved_owner'}
    if build is None:
        return {'state':'requires_importer_buildinfo','candidates':candidates}
    installed=installed_identities(build['installed_ucrt_records'])
    exact=[]; stale=[]
    for c in candidates:
        n,v=c['name'],c['version']
        records=installed.get(n,set())
        # Match exact signed version including optional epoch. If any record
        # differs, this package snapshot cannot establish the build identity.
        if len(records)>1:return {'state':'ambiguous_build_record','candidates':candidates}
        if records=={(v,'any')} or records=={(v,'x86_64')}:exact.append(c)
        elif records:stale.append(c)
    if len(exact)==1 and not stale:return {'state':'exact_build_owner','owner':exact[0]}
    if stale:return {'state':'stale_signed_snapshot_or_competing_build_version','candidates':candidates}
    if len(exact)>1:return {'state':'ambiguous_build_owner','candidates':exact}
    return {'state':'no_exact_build_owner','candidates':candidates}


def imports(row):
    a=row['normal_imports'];b=row['delay_imports']
    if not isinstance(a,list) or not isinstance(b,list) or any(not DLL.fullmatch(n) or n!=n.casefold() for n in a+b):raise ValueError('invalid inspected import metadata')
    return sorted(set(a+b))


def plan(root,receipts,owners,root_owner):
    # root's signed focal inspection has the old schema; convert only metadata.
    root_name='libmpv-2.dll';root_pkg=root_owner['name'];root_digest=root_owner['archive_sha256']
    nodes={root_name:(root_owner,{'sha256':root['member_sha256'],'machine':'x86_64','normal_imports':root['normal_imports'],'delay_imports':root['delay_imports']})}
    build={}; pkg_seen={}
    for receipt in receipts:
        if receipt.get('scope')!='public developer static metadata only' or receipt.get('signature_validated') is not True:raise ValueError('unverified inspection receipt')
        meta=receipt['identity']; package=meta['name']; owner={'name':package,'version':meta['version'],'archive_sha256':receipt['archive_sha256']}
        if package in pkg_seen and pkg_seen[package]!=owner:raise ValueError('stale/conflicting package versions')
        if package in build and build[package]!=meta:raise ValueError('conflicting same-package build metadata')
        pkg_seen[package]=owner;build[package]=meta
        if package==root_pkg and owner!=root_owner:raise ValueError('root buildinfo/archive mismatch')
        for name,row in receipt['dlls'].items():
            if not DLL.fullmatch(name) or row['machine']!='x86_64':raise ValueError('invalid inspected DLL receipt')
            if name in nodes and nodes[name]!=(owner,row):raise ValueError('ambiguous/conflicting DLL inspection')
            nodes[name]=(owner,row)
    if len(nodes)>MAX_DLLS or len(build)>MAX_PACKAGES:raise ValueError('closure input exceeds bounds')
    pending=deque([root_name]);visited=set(); edges=[];blocked=[];requests=defaultdict(set)
    request_identity={}
    while pending:
        dll=pending.popleft()
        if dll in visited:continue
        visited.add(dll)
        if len(visited)>MAX_DLLS:raise ValueError('DLL closure exceeds bound')
        owner,row=nodes[dll];importer=build.get(owner['name'])
        if importer is None:
            # Smallest-next-step gate: exact importer BUILDINFO must be separately
            # approved, not guessing provider versions or broad recursive downloads.
            request_identity[owner['name']]=owner
            requests[owner['name']] # metadata-only request
        for name in imports(row):
            resolution=select(name,owners.get(name,[]),importer)
            if resolution['state']=='exact_build_owner':
                target=resolution['owner']; key=target['name']
                if name in nodes:
                    if nodes[name][0]!=target:raise ValueError('loaded DLL candidate owner conflict')
                    pending.append(name)
                else:
                    if key in request_identity and request_identity[key]!=target:raise ValueError('conflicting requested package version')
                    if key in pkg_seen and pkg_seen[key]!=target:raise ValueError('signed owner version changed since inspection')
                    request_identity[key]=target;requests[key].add(name)
            elif resolution['state']!='os_or_api_candidate':blocked.append({'importer':dll,'dll':name,**resolution})
            edges.append({'importer':dll,'dll':name,**resolution})
            if len(edges)>MAX_DLLS*128:raise ValueError('edge count exceeds bound')
    if len(requests)>MAX_PACKAGES or sum(len(v) for v in requests.values())>MAX_DLLS:raise ValueError('requested closure exceeds bound')
    # Reject unsolicited DLL payload inspections not reachable by approved owner edges.
    if set(nodes)-visited:raise ValueError('inspection contains unreachable DLLs; do not inspect speculative packages')
    proposed=[{**request_identity[k],'requested_dlls':sorted(v),'requires_independent_signature_pin_and_approval':True} for k,v in sorted(requests.items())]
    return {'scope':'source-only static candidate frontier; never fetch by this plan','root':root_owner,'visited_dlls':sorted(visited),'edges':edges,'blocked':blocked,
            'next_package_proposals':proposed,'static_candidate_closure_complete':not proposed and not blocked,
            'runtime_verified':False,'redistribution_allowed':False}


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--root',type=Path,required=True);ap.add_argument('--root-sha256',required=True)
    ap.add_argument('--files-db',type=Path,required=True);ap.add_argument('--files-db-sha256',required=True)
    ap.add_argument('--files-sig',type=Path,required=True);ap.add_argument('--files-sig-sha256',required=True)
    ap.add_argument('--receipt',action='append',nargs=2,default=[],metavar=('PATH','SHA256'))
    a=ap.parse_args();sha_file(a.root,a.root_sha256);sha_file(a.files_db,a.files_db_sha256);sha_file(a.files_sig,a.files_sig_sha256)
    root=json.loads(a.root.read_text());receipts=[]
    for path,digest in a.receipt:
        p=Path(path);sha_file(p,digest);receipts.append(json.loads(p.read_text()))
    if root['authenticated_input_digest_pins_checked']['files_db']!=a.files_db_sha256 or root['authenticated_input_digest_pins_checked']['files_sig']!=a.files_sig_sha256:raise ValueError('signed repository snapshot changed')
    desired=set(root['normal_imports']+root['delay_imports']+['libmpv-2.dll'])
    for receipt in receipts:
        for row in receipt['dlls'].values():desired.update(imports(row))
    if len(desired)>MAX_DLLS:raise ValueError('import name bound')
    with archive(a.files_db) as t:owners=files_candidates(t,desired)
    root_candidates=[x for x in owners['libmpv-2.dll'] if x['archive_sha256']==root['authenticated_input_digest_pins_checked']['package']]
    if len(root_candidates)!=1:raise ValueError('root signed owner no longer exact')
    result=plan(root,receipts,owners,root_candidates[0]);result['signed_files_snapshot_sha256']=a.files_db_sha256
    print(json.dumps(result,sort_keys=True,indent=2))
if __name__=='__main__':main()
