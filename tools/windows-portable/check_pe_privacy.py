#!/usr/bin/env python3
"""Fail-closed, source-only PE privacy preflight for explicitly selected x64 artifacts.

Provide a JSON list of actual private absolute build-directory roots in
NUVIO_PRIVATE_ROOTS_JSON (environment, never printed). Pass exact artifact paths
as positional operands. No path, marker, string, unknown section name or raw
binary bytes are serialized. No target execution, recursion or network.
"""
from pathlib import Path
import json
import os
import re
import stat
import struct
import sys

MAX_FILE = 256 * 1024 * 1024
MAX_ARTIFACTS = 128
MAX_ROOTS = 32
MAX_ROOT_BYTES = 1024
MAX_DISTINCT_HITS = 262144
ROOT_ENV = "NUVIO_PRIVATE_ROOTS_JSON"
CLASSES = ("rdata", "debug", "text", "data", "other_section", "outside_sections", "cross_region")
ENCODINGS = ("ascii_or_utf8", "utf16le")
# Root-prefix must terminate as a path or a path-valued argument; not a longer sibling name.
BOUNDARY = frozenset(b"/\\\x00\t\r\n \"'=;,:)]}>")

class InvalidInput(Exception):
    pass

class EvidenceLimit(Exception):
    pass

def need(ok):
    if not ok:
        raise InvalidInput()

def roots_to_needles(roots):
    need(isinstance(roots, list) and 1 <= len(roots) <= MAX_ROOTS)
    needles = set()
    for raw in roots:
        need(isinstance(raw, str) and raw.isprintable() and not any(ord(ch) < 32 for ch in raw))
        need(0 < len(raw.encode("utf-8")) <= MAX_ROOT_BYTES)
        root = raw.replace("\\", "/").rstrip("/")
        drive = re.match(r"^[A-Za-z]:/", root) is not None
        unc = root.startswith("//")
        posix = root.startswith("/") and not unc
        need(drive or unc or posix)
        rest = root[3:] if drive else root[2:] if unc else root[1:]
        pieces = rest.split("/")
        # Refuse isolated tokens/root drives/generic one-component paths.
        need(len(pieces) >= (3 if unc else 2) and all(p not in ("", ".", "..") for p in pieces))
        need(all(p.strip() == p for p in pieces))
        # Recognize forms that production build flags and generated metadata use.
        back = root.replace("/", "\\")
        forms = {root, back, back.replace("\\", "\\\\"), root.replace("/", "\\/")}
        for form in forms:
            for enc, codec in (("ascii_or_utf8", "utf-8"), ("utf16le", "utf-16le")):
                token = form.encode(codec)
                # Case-insensitive byte comparison is limited to ASCII Windows roots.
                insensitive = (drive or unc) and form.isascii()
                needles.add((enc, token.lower() if insensitive else token, insensitive))
    need(needles)
    return needles

def regular_file(path):
    before = path.lstat()
    need(stat.S_ISREG(before.st_mode) and not path.is_symlink())
    need(not getattr(before, "st_file_attributes", 0) & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0))
    need(0 < before.st_size <= MAX_FILE)
    fd = os.open(path, os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0))
    with os.fdopen(fd, "rb") as f:
        opened = os.fstat(f.fileno())
        need(stat.S_ISREG(opened.st_mode) and opened.st_size == before.st_size)
        need((opened.st_dev, opened.st_ino) == (before.st_dev, before.st_ino))
        data = f.read(MAX_FILE + 1)
        after = os.fstat(f.fileno())
        need(len(data) == before.st_size == after.st_size)
        need(opened.st_mtime_ns == after.st_mtime_ns and opened.st_ctime_ns == after.st_ctime_ns)
    final_path = path.lstat()
    need(stat.S_ISREG(final_path.st_mode) and not path.is_symlink())
    need((final_path.st_dev, final_path.st_ino, final_path.st_size,
          final_path.st_mtime_ns, final_path.st_ctime_ns) ==
         (after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns, after.st_ctime_ns))
    return data

def u16(data, at):
    need(0 <= at and at + 2 <= len(data))
    return struct.unpack_from("<H", data, at)[0]

def u32(data, at):
    need(0 <= at and at + 4 <= len(data))
    return struct.unpack_from("<I", data, at)[0]

def section_class(name):
    name = name.lower()
    if name.startswith((b".debug", b".zdebug")):
        return "debug"
    if name == b".rdata" or name.startswith(b".rdata$"):
        return "rdata"
    if name == b".text" or name.startswith(b".text$"):
        return "text"
    if name == b".data" or name.startswith(b".data$"):
        return "data"
    return "other_section"

def pe_regions(data):
    need(64 <= len(data) <= MAX_FILE and data[:2] == b"MZ")
    pe = u32(data, 60)
    need(64 <= pe <= len(data) - 24 and data[pe:pe + 4] == b"PE\0\0")
    need(u16(data, pe + 4) == 0x8664)  # x64 runtime/application gate
    n = u16(data, pe + 6)
    need(1 <= n <= 96)
    op = pe + 24
    opt_size = u16(data, pe + 20)
    need(opt_size >= 112 and op + opt_size + 40 * n <= len(data))
    need(u16(data, op) == 0x20B)
    header_size = u32(data, op + 60)
    need(op + opt_size + 40 * n <= header_size <= len(data))
    symptr = u32(data, pe + 12)
    symcount = u32(data, pe + 16)
    need(symptr or not symcount)
    strbase = symptr + symcount * 18
    strlen = 0
    if symptr:
        need(symptr >= header_size and strbase + 4 <= len(data))
        strlen = u32(data, strbase)
        need(4 <= strlen <= len(data) - strbase)
    regions = []
    for i in range(n):
        pos = op + opt_size + i * 40
        name = data[pos:pos + 8].rstrip(b"\0")
        need(name)
        if name.startswith(b"/"):
            need(name[1:].isdigit() and symptr)
            index = int(name[1:])
            need(4 <= index < strlen)
            end = data.find(b"\0", strbase + index, min(strbase + strlen, strbase + index + 256))
            need(end != -1 and end > strbase + index)
            name = data[strbase + index:end]
        size = u32(data, pos + 16)
        start = u32(data, pos + 20)
        if size:
            need(header_size <= start < len(data) and start + size <= len(data))
            need(not symptr or start + size <= symptr)
            regions.append((start, start + size, section_class(name)))
    need(regions)
    regions.sort()
    need(all(a[1] <= b[0] for a, b in zip(regions, regions[1:])))
    return regions

def boundary_at(data, pos, enc):
    if pos == len(data):
        return True
    if enc == "ascii_or_utf8":
        return data[pos] in BOUNDARY
    if pos + 1 == len(data):
        return data[pos] == 0  # truncated terminator still exposes the full marker
    return data[pos + 1] == 0 and data[pos] in BOUNDARY

def find_hits(data, needles):
    # Distinct offset per encoding; overlapping roots/forms do not double count.
    hits = {enc: {} for enc in ENCODINGS}
    folded = None
    for enc, token, insensitive in needles:
        if insensitive and folded is None:
            folded = data.lower()
        haystack = folded if insensitive else data
        start = 0
        while True:
            pos = haystack.find(token, start)
            if pos < 0:
                break
            end = pos + len(token)
            if boundary_at(data, end, enc):
                hits[enc][pos] = max(hits[enc].get(pos, 0), len(token))
                if len(hits[enc]) > MAX_DISTINCT_HITS:
                    raise EvidenceLimit()
            start = pos + 1
    return hits

def scan_pe(data, roots):
    needles = roots_to_needles(roots)
    regions = pe_regions(data)
    hits = find_hits(data, needles)
    counts = {enc: {name: 0 for name in CLASSES} for enc in ENCODINGS}
    for enc, found in hits.items():
        for pos, length in found.items():
            stop = pos + length
            cls = "outside_sections"
            for begin, end, category in regions:
                if begin <= pos and stop <= end:
                    cls = category
                    break
                if max(begin, pos) < min(end, stop):
                    cls = "cross_region"
            counts[enc][cls] += 1
    total = sum(v for groups in counts.values() for v in groups.values())
    return {
        "status": "blocked" if total else "clear_for_supplied_markers",
        "file_bytes": len(data),
        "file_backed_sections": len(regions),
        "counts": counts,
        "total_distinct_hits": total,
    }

def main(argv):
    # No argparse error echoing potentially sensitive argv or environment strings.
    if not 1 <= len(argv) <= MAX_ARTIFACTS:
        return {"status": "blocked", "reason": "explicit_artifacts_required"}, 2
    try:
        # Validate even if files are unavailable; never expose malformed root values.
        raw = os.environ.get(ROOT_ENV)
        need(raw is not None and len(raw) <= 64 * 1024)
        roots = json.loads(raw)
        roots_to_needles(roots)
    except Exception:
        return {"status": "blocked", "reason": "actual_private_roots_required"}, 2
    results = []
    code = 0
    for index, value in enumerate(argv):
        try:
            result = scan_pe(regular_file(Path(value)), roots)
            if result["total_distinct_hits"]:
                code = max(code, 1)
        except EvidenceLimit:
            result = {"status": "blocked", "reason": "marker_count_bound_exceeded"}
            code = 2
        except Exception:
            result = {"status": "blocked", "reason": "invalid_or_unreadable_x64_pe"}
            code = 2
        results.append({"artifact_index": index, **result})
    return {"status": "blocked" if code else "clear_for_supplied_markers", "artifacts": results}, code

if __name__ == "__main__":
    try:
        report, status = main(sys.argv[1:])
    except Exception:
        report, status = {"status": "blocked", "reason": "preflight_error"}, 2
    print(json.dumps(report, sort_keys=True))
    raise SystemExit(status)
