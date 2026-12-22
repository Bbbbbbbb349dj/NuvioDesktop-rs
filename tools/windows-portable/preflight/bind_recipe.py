#!/usr/bin/env python3
"""Bind an independently obtained official packaging recipe to signed BUILDINFO.
No network, source execution, or complete corresponding-source assertion.
"""
import argparse
import json
from pathlib import Path
import re
from pe_preflight import sha_file


def bind(receipt,path,commit,repo_path):
    if receipt.get('scope')!='public developer static metadata only' or receipt.get('signature_validated') is not True:raise ValueError('signed package inspection receipt required')
    info=receipt['identity'];base=info['pkgbase']
    if not re.fullmatch('[A-Za-z0-9+_.-]+',base) or not re.fullmatch('[a-f0-9]{40}',commit) or repo_path!=base+'/PKGBUILD':raise ValueError('expected exact pinned package-base recipe path')
    digest=sha_file(path,info['pkgbuild_sha256sum'])
    return {'scope':'exact PKGBUILD bytes matched signed BUILDINFO; source tarballs, patches, licenses and rebuild not verified',
            'name':info['name'],'version':info['version'],'archive_sha256':receipt['archive_sha256'],
            'primary_fingerprint':receipt['primary_fingerprint'],'pkgbuild_sha256sum':digest,
            'official_source_url':f'https://github.com/msys2/MINGW-packages/blob/{commit}/{repo_path}',
            'corresponding_source_complete':False,'redistribution_allowed':False}


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--receipt',type=Path,required=True);p.add_argument('--receipt-sha256',required=True);p.add_argument('--recipe',type=Path,required=True);p.add_argument('--commit',required=True);p.add_argument('--repo-path',required=True);a=p.parse_args()
    sha_file(a.receipt,a.receipt_sha256)
    print(json.dumps(bind(json.loads(a.receipt.read_text()),a.recipe,a.commit,a.repo_path),indent=2,sort_keys=True))
if __name__=='__main__':main()
