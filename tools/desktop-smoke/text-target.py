#!/usr/bin/env python3
"""Resolve fixed labels in client-pixel OCR; never emit arbitrary recognized text."""
import argparse
import csv
import sys
from collections import defaultdict

LABELS = ("Home", "No content sources", "Add an addon", "Search settings...",
          "Settings", "You", "Account", "Account and sync status",
          "This installation uses local storage.", "Edit profile",
          "This device only", "Choose your profile color.", "Save", "Cancel")
NAV = ("Home", "Settings")
# Diagnostics-only fixed labels; not added to targeting allowlist.
DIAGNOSTIC_LABELS = LABELS + ("Search", "Library", "Discover", "Addons", "Profiles",
                             "Sign in", "Something went wrong", "Try again",
                             "Loading", "Error", "Continue watching",
                             "Could not load Home", "Some Home catalogs could not be loaded.", "Retry",
                             "No catalogs available", "No sources available", "No enabled sources are available for Home.")


def words(label):
    return [word.strip("….,:").casefold() for word in label.split()]


def find(rows, needle, exact_line=True, width=None, height=None):
    groups = defaultdict(list)
    for r in rows:
        if r['level'] == '5' and r['text'].strip() and float(r['conf']) >= 45:
            left, top, w, h = (int(r[k]) for k in ('left','top','width','height'))
            if min(left, top) < 0 or min(w, h) <= 0:
                continue
            if (width is not None and left+w > width) or (height is not None and top+h > height):
                continue
            groups[tuple(r[k] for k in ('page_num','block_num','par_num','line_num'))].append(r)
    matches = []
    for line in groups.values():
        n = len(needle)
        if exact_line and len(line) != n:
            continue
        for i in range(len(line)-n+1):
            part = line[i:i+n]
            if words(' '.join(r['text'] for r in part)) != needle:
                continue
            x=min(int(r['left']) for r in part)
            y=min(int(r['top']) for r in part)
            right=max(int(r['left'])+int(r['width']) for r in part)
            bottom=max(int(r['top'])+int(r['height']) for r in part)
            matches.append(((x+right)//2,(y+bottom)//2))
    return matches


def nav_points(rows, width, height):
    # The left crop alone is not permission to click: require two distinct,
    # unique, vertically separated sidebar labels in the same x corridor.
    home, settings = (find(rows, words(label), False, width, height) for label in NAV)
    if len(home) > 1 or len(settings) > 1:
        raise ValueError("ambiguous navigation labels")
    if not home or not settings:
        return None
    h, s = home[0], settings[0]
    if abs(h[0]-s[0]) > 75 or abs(h[1]-s[1]) < 36:
        return None
    return dict(zip(NAV, (h, s)))


def settings_row(rows, width, height):
    """Independent Settings-only route: match genuine text in the last nav row.

    The expanded production sidebar is 192 client pixels wide. Four 56px
    rows centered vertically put Settings at h/2+84. The center must be
    positively recognized in the interior, not an arbitrary geometric click.
    """
    if width != 192 or not 750 <= height <= 1000:
        raise ValueError("unexpected Settings sidebar geometry")
    matches = find(rows, words("Settings"), False, width, height)
    if len(matches) > 1:
        raise ValueError("ambiguous Settings label")
    if not matches:
        return None
    x, y = matches[0]
    if not 40 <= x <= 176 or abs(y - (height / 2 + 84)) > 18:
        raise ValueError("Settings is not within the expected native nav row")
    return x, y


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('tsv')
    parser.add_argument('label')
    parser.add_argument('--mode', choices=('exact','phrase','sidebar','settings-row'), default='exact')
    parser.add_argument('--width', type=int, required=True)
    parser.add_argument('--height', type=int, required=True)
    args = parser.parse_args()
    if not (0 < args.width <= 1600 and 0 < args.height <= 1000):
        return 2
    with open(args.tsv) as f:
        rows = list(csv.DictReader(f, delimiter='\t'))
    if args.label == '--counts':
        for label in DIAGNOSTIC_LABELS:
            points = find(rows, words(label), False, args.width, args.height)
            exact = find(rows, words(label), True, args.width, args.height)
            # Fixed labels and capped geometry only; never raw OCR.
            print(f"{label}: phrase={len(points)} exact={len(exact)} xy={points[:4]}")
        return 0
    if words(args.label) not in [words(label) for label in LABELS]:
        return 2
    if args.mode == 'settings-row':
        if args.label != 'Settings':
            return 2
        try:
            found = settings_row(rows,args.width,args.height)
        except ValueError:
            return 2
        if found is None:
            return 1
        print(*found)
        return 0
    if args.mode == 'sidebar':
        try:
            found = nav_points(rows,args.width,args.height)
        except ValueError:
            return 2
        if found is None or args.label not in found:
            return 1
        print(*found[args.label])
        return 0
    points = find(rows, words(args.label), args.mode == 'exact',args.width,args.height)
    if len(points) == 1:
        print(*points[0])
        return 0
    return 2 if points else 1


if __name__ == '__main__':
    sys.exit(main())
