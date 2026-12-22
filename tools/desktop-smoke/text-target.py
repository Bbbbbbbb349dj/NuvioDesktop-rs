#!/usr/bin/env python3
"""Resolve one exact visible text span in a Tesseract TSV window capture."""
import csv, sys
from collections import defaultdict

def words(label):
    return [word.strip("….,:").casefold() for word in label.split()]


def find(rows, needle, exact_line=True):
    groups = defaultdict(list)
    for r in rows:
        if r['level']=='5' and r['text'].strip() and float(r['conf']) >= 45:
            groups[tuple(r[k] for k in ('page_num','block_num','par_num','line_num'))].append(r)
    matches=[]
    for line in groups.values():
        n=len(needle)
        if exact_line and len(line) != n: continue
        for i in range(len(line)-n+1):
            part=line[i:i+n]
            if words(' '.join(r['text'] for r in part)) != needle: continue
            x=min(int(r['left']) for r in part); y=min(int(r['top']) for r in part)
            right=max(int(r['left'])+int(r['width']) for r in part)
            bottom=max(int(r['top'])+int(r['height']) for r in part)
            matches.append(((x+right)//2,(y+bottom)//2))
    return matches

if __name__=='__main__':
    with open(sys.argv[1]) as f:
        rows = list(csv.DictReader(f, delimiter="\t"))
    if len(sys.argv) > 2 and sys.argv[2] == "--counts":
        # Do not echo arbitrary OCR, only these fixed source-backed labels and counts.
        for label in ("Home", "No content sources", "Add an addon", "Search settings...",
                      "Settings", "You", "Account", "Account and sync status",
                      "This installation uses local storage.", "Edit profile",
                      "This device only", "Choose your profile color.", "Save", "Cancel"):
            print(f"{label}: {len(find(rows, words(label), exact_line=False))}")
        sys.exit(0)
    matches = find(rows, words(sys.argv[2]), exact_line=(len(sys.argv) < 4 or sys.argv[3] != "--phrase"))
    if len(matches)==1:
        print(*matches[0]); sys.exit(0)
    if len(matches)>1: sys.exit(2)
    sys.exit(1)
