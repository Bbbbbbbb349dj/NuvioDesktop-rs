#!/usr/bin/env python3
"""Strict anchor geometry for genuine pinned root/folder editor pairs; not overall pixel equivalence."""
import argparse
import hashlib
import json
from pathlib import Path
from PIL import Image, ImageChops

PINNED = {
    'root': 'b8f699bad26837e47c2a80fcc6772baa10aca41b02cb1be2e3a68db83ccc4d72',
    'root-tall': 'a28b317c12a1cef5efc055751a6f214eb8414b71f325b2689ee3bbcbb40f0304',
    'folder': '06c20ce1d68ce5e605ea0df94f8ddea632b1a80e0aacaa174ab85f3c50d5770c',
    'folder-tall': '40106bb7e0ac474de6b6559ac31f1c506223f6bf4a4d62eefb20214bd06028b0',
}

shared = {
    'back': ((24,18,57,51),'ink'),
    'header-title': ((64,10,380,54),'ink'),
    'fullscreen': ((958,15,1009,56),'ink'),
}
root_anchors = {
    'name-field': ((9,68,1014,132),'field'),
    'name-ink': ((24,86,145,116),'ink'),
    'backdrop-field': ((9,137,1014,202),'field'),
    'pin-card': ((9,204,1014,299),'panel'),
    'view-card': ((9,299,1014,425),'panel'),
    'selected-layout-chip': ((26,343,128,397),'chosen'),
}
folder_anchors = {
    'help-card': ((8,68,1014,133),'panel'),
    'basics-card': ((8,156,1014,260),'panel'),
    'name-field': ((27,176,997,242),'field'),
    'name-ink': ((43,195,146,224),'ink'),
    'cover-card': ((8,285,1014,474),'panel'),
    'cover-label': ((24,304,109,332),'ink'),
}

def sample(image, roi, field):
    x,y,*_=roi
    area=image.crop(roi)
    accepted={'field':lambda rgb:rgb==(34,34,34),'panel':lambda rgb:rgb==(26,26,26),
              'ink':lambda rgb:min(rgb)>140,'chosen':lambda rgb:rgb==(74,68,88)}
    mask=Image.new("L",area.size)
    mask.putdata([255 if accepted[field](pixel) else 0 for pixel in area.getdata()])
    box=mask.getbbox()
    return [x+box[0],y+box[1],x+box[2],y+box[3]] if box else None

def open_source(path, size):
    if path.is_symlink() or path.stat().st_nlink != 1:
        raise ValueError(f"{path}: linked source")
    image=Image.open(path).convert("RGB")
    if image.size != size:
        raise ValueError(f"{path}: wrong viewport")
    return image,hashlib.sha256(path.read_bytes()).hexdigest()

def measure(original,rendered,case):
    folder=case.startswith('folder')
    height=860 if 'tall' in case else 576
    anchors=dict(shared)
    anchors.update(folder_anchors if folder else root_anchors)
    anchors['footer-card']=((9,height-70,1014,height),'ink')
    if case=='root-tall':
        anchors['folder-card']=((9,575,1016,747),'panel')
        anchors['folder-name']=((24,594,176,625),'ink')
    if case=='folder-tall':
        anchors['shape-card']=((8,476,1014,733),'panel')
        anchors['shape-title']=((23,490,152,519),'ink')
    record={"anchors":{}}
    failures=[]
    for anchor,(roi,kind) in anchors.items():
        ref=sample(original,roi,kind)
        if ref is None:
            raise ValueError(f"{case}/{anchor}: missing pinned original anchor")
        item={'roi':roi,'release_box':ref}
        if rendered is not None:
            box=sample(rendered,roi,kind)
            item['native_box']=box
            change=[a-b for a,b in zip(box,ref)] if box else None
            item['edge_delta_px']=change
            if change is None:
                failures.append(f"{anchor}: missing or unreadable native anchor")
            elif max(map(abs,change))>2:
                failures.append(f"{anchor}: {change} outside ±2 px per edge")
            delta=ImageChops.difference(original.crop(roi),rendered.crop(roi))
            first,second,third=delta.split()
            bins=ImageChops.lighter(ImageChops.lighter(first,second),third).histogram()
            item['roi_rgb_gt16_fraction']=sum(bins[17:])/sum(bins)
        record['anchors'][anchor]=item
    return dict(record,failures=failures)


def main():
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("release",type=Path)
    cli.add_argument("native",type=Path,nargs="?")
    cli.add_argument("--state",choices=PINNED)
    args=cli.parse_args()
    report={}
    native_hashes=set()
    for case in [args.state] if args.state else PINNED:
        height=860 if 'tall' in case else 576
        name=f'collection-edit-{case}.png'
        original,digest=open_source(args.release/name,(1024,height))
        if digest!=PINNED[case]:
            raise ValueError(f"{name}: not the pinned packaged frame")
        if args.native:
            rendered,n_digest=open_source(args.native/f'native-{name}',(1024,height))
            if n_digest in PINNED.values() or n_digest in native_hashes:
                raise ValueError("A packaged or repeated frame cannot substitute for fresh state output")
            native_hashes.add(n_digest)
        else:
            rendered=None
        report[case]=measure(original,rendered,case)
        report[case]['release_sha256']=digest
        if rendered is not None:
            report[case]['native_sha256']=n_digest
    print(json.dumps(report,indent=2))
    if args.native and any(v["failures"] for v in report.values()):
        raise SystemExit(1)


if __name__=="__main__":
    main()
