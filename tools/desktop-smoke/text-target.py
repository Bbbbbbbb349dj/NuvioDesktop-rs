#!/usr/bin/env python3
"""Resolve one exact visible text span in a Tesseract TSV window capture."""
import csv, sys
from collections import defaultdict

def find(rows, needle):
    groups = defaultdict(list)
    for r in rows:
        if r['level']=='5' and r['text'].strip() and float(r['conf']) >= 45:
            groups[tuple(r[k] for k in ('page_num','block_num','par_num','line_num'))].append(r)
    matches=[]
    for line in groups.values():
        n=len(needle)
        for i in range(len(line)-n+1):
            part=line[i:i+n]
            if [r['text'].strip('….,:').casefold() for r in part] != needle: continue
            x=min(int(r['left']) for r in part); y=min(int(r['top']) for r in part)
            right=max(int(r['left'])+int(r['width']) for r in part)
            bottom=max(int(r['top'])+int(r['height']) for r in part)
            matches.append(((x+right)//2,(y+bottom)//2))
    return matches

if __name__=='__main__':
    with open(sys.argv[1]) as f:
        matches=find(csv.DictReader(f, delimiter='\t'), sys.argv[2].casefold().split())
    if len(matches)==1:
        print(*matches[0]); sys.exit(0)
    if len(matches)>1: sys.exit(2)
    sys.exit(1)
