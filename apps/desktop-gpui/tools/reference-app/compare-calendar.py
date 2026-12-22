#!/usr/bin/env python3
"""Measure untouched fixed-US/UTC Calendar frames; report rather than mask differences."""
import argparse
import hashlib
import json
from pathlib import Path
from PIL import Image, ImageChops

cli = argparse.ArgumentParser(description=__doc__)
cli.add_argument("release", type=Path)
cli.add_argument("native", type=Path, nargs="?")
args = cli.parse_args()
PINNED = {
    'calendar-month': '4a5ed9e9662b254b51ba591c0df8995ef321b90cd555de145e80523fa02b2e12',
    'calendar-month-selected': 'c06171e1c44b669d370e7daf553171ff8ff40330f9ef5b9c4de67cb357f34afc',
    'calendar-agenda': 'c44e5d005f3c4beede53cad361a2e2dc8043354573fce32620600d3010a7bf7a',
    'calendar-compact-month': '4ed7d723064d0268300956ee74b4aca09a2d84e126474e906a8059b93e8049d1',
    'calendar-compact-agenda': '4d5639d485450a9faf8eddc44fbf0232a71ddfa452bfbc858fe33a6f2a36f97b',
    'calendar-empty': 'a363cac9d046213fc89583d6cf57fbc1e24aef2bcf71904e5fce1b2f1d311e67',
}
regions = {
    "calendar-month": {"header":((64,12,257,55),"ink"),"month":((8,83,194,116),"ink"),
        "last_full_row_first_cell":((10,625,109,748),"cell"),"panel":((670,68,1017,749),"panel"),
        "panel_date":((691,84,940,112),"ink"),"mode":((959,13,1010,58),"ink")},
    "calendar-month-selected": {"header":((64,12,257,55),"ink"),"month":((8,83,194,116),"ink"),
        "panel":((670,68,1017,749),"panel"),"panel_date":((691,84,940,112),"ink"),
        "episode_placeholder":((694,142,817,223),"cell"),"episode_title":((811,146,968,176),"ink")},
    "calendar-agenda": {"header":((64,12,257,55),"ink"),"date_badge":((19,102,75,180),"ink"),
        "agenda_card":((85,65,344,216),"cell"),"mode":((959,13,1010,58),"ink")},
    "calendar-compact-month": {"month":((62,13,228,55),"ink"),
        "weekday_sun":((23,63,75,83),"ink"),"last_full_row_first_cell":((10,465,83,566),"cell"),
        "panel_date":((513,62,721,86),"ink"),"mode":((959,13,1010,58),"ink")},
    "calendar-compact-agenda": {"header":((62,13,228,55),"ink"),"date_badge":((17,72,72,147),"ink"),
        "episode_placeholder":((75,72,189,147),"cell"),"episode_title":((190,75,327,105),"ink"),
        "mode":((959,13,1010,58),"ink")},
    "calendar-empty": {"header":((64,12,257,55),"ink"),"empty_surface":((8,68,1016,200),"panel"),
        "mode":((959,13,1010,58),"ink")}
}

# Independent access/geometry anchors added after the initial render revealed
# dark-on-dark icons and a Next chip spanning the panel, not replacing any original ROI.
for name, anchors in regions.items():
    anchors["back"] = ((24,18,57,51),"ink")
    if name == "calendar-month":
        anchors["next_release_outline"] = ((698,141,998,193),"outline")
    if name == "calendar-compact-month":
        anchors["next_release_outline"] = ((513,119,1010,173),"outline")


def measure(shot, area, channel):
    x,y,*_=area
    image=shot.crop(area)
    # Exact structure greys, or unclipped bright text/icon sample.
    lut = {"ink": lambda p:min(p)>=135, "cell": lambda p:p==(34,34,34),
           "panel":lambda p:p==(26,26,26),
           "outline":lambda p:55 <= p[0] <= 65 and 61 <= p[1] <= 67 and 61 <= p[2] <= 67}
    mask = Image.new("L",image.size)
    mask.putdata([255 if lut[channel](p) else 0 for p in image.getdata()])
    bounds=mask.getbbox()
    return [x+bounds[0],y+bounds[1],x+bounds[2],y+bounds[3]] if bounds else None

def load(filename, state):
    shot=Image.open(filename).convert("RGB")
    if shot.size!=(1024,576 if "-compact-" in state else 760):
        raise ValueError(f"{filename}: unexpected viewport")
    return shot

result={}
any_failure = False
for state,anchors in regions.items():
    ref=args.release / f"{state}.png"
    original=load(ref,state)
    native=args.native / f"native-{state}.png" if args.native else None
    release_hash = hashlib.sha256(ref.read_bytes()).hexdigest()
    if release_hash != PINNED[state]:
        raise ValueError(f"{ref}: not the pinned official screenshot")
    r={"release_sha256":release_hash,"anchors":{}}
    failures = []
    if native and (native.is_symlink() or native.stat().st_nlink != 1):
        raise ValueError(f"{native}: linked file is not independent native evidence")
    rendered=load(native,state) if native else None
    if rendered:
        native_hash = hashlib.sha256(native.read_bytes()).hexdigest()
        if native_hash in PINNED.values():
            raise ValueError(f"{native}: a pinned release screenshot cannot stand in for native output")
    for name,(area,channel) in anchors.items():
        ref_box=measure(original,area,channel)
        assert ref_box is not None, (state,name)
        sample={"region":area,"reference":ref_box}
        if rendered:
            new_box=measure(rendered,area,channel)
            sample["native"]=new_box
            sample["edge_delta_px"]=[n-o for n,o in zip(new_box,ref_box)] if new_box else None
            if new_box is None:
                failures.append(f"{name}: unreadable or missing native anchor")
            elif any(abs(d) > 2 for d in sample["edge_delta_px"]):
                failures.append(f"{name}: edge delta {sample['edge_delta_px']} outside ±2 px")
            sample["region_rgb_gt16_fraction"]=round(sum(max(v)>16 for v in ImageChops.difference(
               original.crop(area),rendered.crop(area)).getdata())/((area[2]-area[0])*(area[3]-area[1])),8)
        r["anchors"][name]=sample
    if rendered:
        r["native_sha256"]=native_hash
        r["failures"] = failures
        any_failure |= bool(failures)
    result[state]=r
print(json.dumps(result,indent=2))
if args.native and any_failure:
    raise SystemExit(1)
