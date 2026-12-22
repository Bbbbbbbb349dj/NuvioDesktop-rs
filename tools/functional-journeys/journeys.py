"""Execute only discovered real_desktop_ ignored tests in the isolated native harness."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time

from parse_results import discover, emit, safe_text, verify

def digest(p):
    with p.open("rb") as f: return hashlib.file_digest(f,"sha256").hexdigest()

def select_binary(cargo_output, target):
    """Select the exact Cargo-produced native test binary (not the release app)."""
    entries=set()
    target=Path(target).resolve(strict=True)
    for line in Path(cargo_output).read_text().splitlines():
        msg=json.loads(line)
        obj=msg.get("target",{})
        if (msg.get("reason")=="compiler-artifact" and obj.get("name")=="nuvio-gpui"
                and obj.get("kind")==["bin"] and msg.get("profile",{}).get("test") is True
                and msg.get("executable")):
            entries.add(msg["executable"])
    if len(entries)!=1: raise ValueError("unexpected-native-test-executable-count")
    raw=Path(entries.pop())
    exe=raw.resolve(strict=True)
    if raw != exe or not exe.is_relative_to(target) or not exe.is_file() or not os.access(exe,os.X_OK):
        raise ValueError("invalid-native-test-executable")
    return exe

def command(args, log, timeout):
    with log.open("wb") as f:
        return subprocess.run(args, stdout=f, stderr=subprocess.STDOUT, timeout=timeout).returncode

def main():
    if len(sys.argv)==4 and sys.argv[1]=="select":
        print(select_binary(sys.argv[2],sys.argv[3]))
        return 0
    if len(sys.argv)!=4 or sys.argv[1]!="run": raise ValueError("usage")
    exe=Path(sys.argv[2]).resolve(strict=True)
    scratch=Path(sys.argv[3]).resolve(strict=True)
    initial=digest(exe)
    start=time.monotonic()
    listing=scratch/"test-list.txt"
    output=scratch/"test-results.txt"
    if command([str(exe),"--list","--ignored","real_desktop_"],listing,30)!=0:
        raise ValueError("discovery-exit-nonzero")
    expected=discover(safe_text(listing))
    rc=command([str(exe),"--ignored","--test-threads=1","real_desktop_"],output,900)
    summary=verify(expected,safe_text(output),rc)
    final=digest(exe)
    summary["elapsed_ms"]=round((time.monotonic()-start)*1000)
    summary["binary_sha256"]=initial
    summary["binary_unchanged"]=initial==final
    summary["passed"]=summary["passed"] and summary["binary_unchanged"]
    emit(summary)
    return 0 if summary["passed"] else 1

if __name__=="__main__":
    try: sys.exit(main())
    except subprocess.TimeoutExpired:
        emit({"passed":False,"error":"test-command-timeout"})
        sys.exit(1)
    except (OSError,ValueError,TypeError) as err:
        known = {"output-too-large","unexpected-list-format","duplicate-listed-test","invalid-list-summary",
                 "too-few-discovered-journeys","invalid-discovery-identifiers","duplicate-result","unexpected-result",
                 "malformed-result","incomplete-run","inconsistent-summary","discovery-exit-nonzero",
                 "unexpected-native-test-executable-count","invalid-native-test-executable"}
        tag = str(err) if isinstance(err, ValueError) and str(err) in known else "invalid-or-incomplete-test-evidence"
        emit({"passed":False,"error":tag})
        sys.exit(1)
