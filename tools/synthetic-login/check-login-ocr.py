#!/usr/bin/env python3
"""Check positive fixed login labels from disposable loopback test build only."""
import csv
import sys
from collections import defaultdict

FIXED = ("welcome back","email","password","sign in")

def check(rows,width,height):
    lines=defaultdict(list)
    for r in rows:
        if r['level']!='5' or float(r['conf'])<45 or not r['text'].strip():
            continue
        x,y,w,h=(int(r[k]) for k in ('left','top','width','height'))
        if min(x,y)<0 or min(w,h)<=0 or x+w>width or y+h>height:
            continue
        lines[tuple(r[k] for k in ('page_num','block_num','par_num','line_num'))].append(r)
    found={}
    for label in FIXED:
        hits=[]
        for line in lines.values():
            if ' '.join(r['text'].strip('….,:').casefold() for r in line)!=label:
                continue
            hits.append(int(line[0]['top']))
        found[label]=hits
    print("; ".join(f"{label}={len(found[label])}" for label in FIXED),file=sys.stderr)
    return all(len(found[k])==1 for k in FIXED) and all(found[a][0]<found[b][0] for a,b in zip(FIXED,FIXED[1:]))

if __name__=='__main__':
    with open(sys.argv[1]) as f:
        ok=check(list(csv.DictReader(f,delimiter='\t')),int(sys.argv[2]),int(sys.argv[3]))
    sys.exit(0 if ok else 1)
