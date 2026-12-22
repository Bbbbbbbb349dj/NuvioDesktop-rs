"""Builder-side exact source-built privacy receipt; read-only admission verifier.

Neither receipt creation nor verification authorizes release or attests that the
provided private roots are complete. No path/root/string contents in receipts.
"""
from pathlib import Path
import hashlib
import json
import os
import re
import stat
import sys

import check_pe_privacy as scanner

RECEIPT_NAME = "runtime-privacy.json"
TARGET = "x86_64-w64-mingw32ucrt"
PROVIDER = "source-built"
SCOPE = "exact-supplied-private-root-markers-only"
SHA = re.compile(r"[a-f0-9]{64}")
DLL = re.compile(r"[a-z0-9][a-z0-9_.+-]{0,122}\.dll")
RESERVED = {"con", "prn", "aux", "nul", *[f"com{i}" for i in range(1,10)], *[f"lpt{i}" for i in range(1,10)]}
MAX_META = 8 * 1024 * 1024
MAX_TOTAL = 2 * 1024**3

def require(c, reason):
    if not c:
        raise ValueError(reason)
def hash_bytes(raw):
    return hashlib.sha256(raw).hexdigest()
def digest(value):
    require(isinstance(value, str) and SHA.fullmatch(value), "runtime-privacy-invalid-sha")
    return value
def keys(row, expected):
    require(isinstance(row, dict) and set(row) == set(expected.split()), "runtime-privacy-record-schema")
def count(value):
    return type(value) is int and value >= 0
def clean_path(value):
    try:
        p = Path(value)
        require(p.is_absolute() and p.resolve(strict=True) == p, "runtime-privacy-canonical-path")
        return p
    except (OSError, RuntimeError, TypeError):
        raise ValueError("runtime-privacy-canonical-path") from None
def plain_dir(value):
    p = clean_path(value)
    st = p.lstat()
    require(stat.S_ISDIR(st.st_mode) and not p.is_symlink() and
            not getattr(st, "st_file_attributes", 0) & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0),
            "runtime-privacy-directory")
    return p
def read_file(path, max_bytes):
    p = clean_path(path)
    st = p.lstat()
    require(stat.S_ISREG(st.st_mode) and st.st_nlink == 1 and
            0 < st.st_size <= max_bytes, "runtime-privacy-file")
    try:
        raw = scanner.regular_file(p)
    except Exception:
        raise ValueError("runtime-privacy-file") from None
    require(len(raw) <= max_bytes, "runtime-privacy-file")
    return raw
def unique_object(pairs):
    out = {}
    for key, value in pairs:
        require(key not in out, "runtime-privacy-duplicate-json-key")
        out[key] = value
    return out
def decode(raw):
    try:
        return json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object,
                          parse_constant=lambda _: (_ for _ in ()).throw(ValueError()))
    except (UnicodeError, ValueError, RecursionError):
        raise ValueError("runtime-privacy-json") from None
def encoded(value):
    return (json.dumps(value, sort_keys=True, indent=2, ensure_ascii=True, allow_nan=False)+"\n").encode("utf-8")

def tool_identity():
    # Bind installed reviewed exact emitter/verifier and scanner source code.
    own = Path(__file__).resolve()
    gate = Path(scanner.__file__).resolve()
    require(own.parent == gate.parent and gate.name == "check_pe_privacy.py", "runtime-privacy-tool-identity")
    return {"receipt_tool_sha256": hash_bytes(read_file(own, MAX_META)),
            "scanner_sha256": hash_bytes(read_file(gate, MAX_META))}

def nominated(rows):
    require(isinstance(rows, list) and 1 <= len(rows) <= scanner.MAX_ARTIFACTS,
            "runtime-privacy-nominated-count")
    result = {}
    for row in rows:
        require(isinstance(row, dict), "runtime-privacy-nominated-row")
        name, size, sha = row.get("name"), row.get("bytes"), row.get("sha256")
        require(isinstance(name, str) and DLL.fullmatch(name) and name not in result and
                name!="mpv-2.dll" and ".." not in name and name.split(".")[0] not in RESERVED and
                type(size) is int and 0 < size <= scanner.MAX_FILE,
                "runtime-privacy-nominated-row")
        result[name] = {"name": name, "bytes": size, "sha256": digest(sha)}
    require("libmpv-2.dll" in result and sum(r["bytes"] for r in result.values()) <= MAX_TOTAL,
            "runtime-privacy-runtime-coverage")
    return result

def runtime_exact(runtime, expected):
    runtime = plain_dir(runtime)
    require({x.name for x in runtime.iterdir()} == set(expected),"runtime-privacy-exact-runtime-set")
    return runtime

def read_runtime_file(runtime, expected):
    raw = read_file(runtime/expected["name"], scanner.MAX_FILE)
    require(len(raw) == expected["bytes"] and hash_bytes(raw) == expected["sha256"],
            "runtime-privacy-runtime-identity")
    return raw

def manifest_info(manifest, manifest_sha):
    manifest = clean_path(manifest)
    require(manifest.name == "runtime-build.json", "runtime-privacy-manifest-name")
    raw = read_file(manifest,MAX_META)
    require(hash_bytes(raw)==digest(manifest_sha), "runtime-privacy-manifest-pin")
    data = decode(raw)
    require(isinstance(data,dict) and type(data.get("schema")) is int and data["schema"]==1 and
            data.get("provider")==PROVIDER and data.get("target")==TARGET,
            "runtime-privacy-manifest-target")
    return manifest, nominated(data.get("dlls"))

def matching_root(runtime, manifest):
    runtime = plain_dir(runtime)
    require(runtime.name=="runtime" and runtime.parent==manifest.parent,
            "runtime-privacy-provider-root")
    return runtime

def root_list(raw):
    require(isinstance(raw, str) and len(raw)<=64*1024,"runtime-privacy-roots-required")
    roots=decode(raw.encode("utf-8"))
    try:
        scanner.roots_to_needles(roots)
        require(len(set(roots))==len(roots),"runtime-privacy-duplicate-roots")
    except Exception:
        raise ValueError("runtime-privacy-roots-required") from None
    return roots

def create_receipt(manifest, manifest_sha, runtime, roots):
    """Builder only: emit no data if a nominated DLL is missing, changed or has a hit."""
    manifest, expected=manifest_info(manifest,manifest_sha)
    runtime=runtime_exact(matching_root(runtime,manifest),expected)
    try:
        scanner.roots_to_needles(roots)
        require(len(set(roots))==len(roots),"runtime-privacy-duplicate-roots")
    except Exception:
        raise ValueError("runtime-privacy-roots-required") from None
    tools=tool_identity()
    files=[]
    for name in sorted(expected):
        file=expected[name]
        data=read_runtime_file(runtime,file)
        try:
            result=scanner.scan_pe(data,roots)
        except Exception:
            raise ValueError("runtime-privacy-scan-failed") from None
        require(result["status"]=="clear_for_supplied_markers" and result["total_distinct_hits"]==0,
                "runtime-privacy-hit")
        files.append({**file,"file_backed_sections":result["file_backed_sections"],
                      "counts":result["counts"],"total_distinct_hits":0})
    # Recheck exact set and bytes after every scan: no mixed-time receipt.
    runtime_exact(runtime,expected)
    for row in expected.values():read_runtime_file(runtime,row)
    require(tool_identity()==tools and hash_bytes(read_file(manifest,MAX_META))==manifest_sha,
            "runtime-privacy-emitter-drift")
    receipt={"schema":1,"provider":PROVIDER,"target":TARGET,"scope":SCOPE,"manifest_sha256":manifest_sha,
             "tool":tools,"provided_root_count":len(roots),"files":files}
    return receipt

def validate_receipt(receipt, manifest_sha, rows):
    """Intrinsic read-only receipt validation; caller still pins the receipt file."""
    expected=nominated(rows)
    keys(receipt,"schema provider target scope manifest_sha256 tool provided_root_count files")
    require(type(receipt["schema"]) is int and receipt["schema"]==1 and
            receipt["provider"]==PROVIDER and receipt["target"]==TARGET and receipt["scope"]==SCOPE and
            receipt["manifest_sha256"]==digest(manifest_sha),"runtime-privacy-manifest-binding")
    keys(receipt["tool"],"receipt_tool_sha256 scanner_sha256")
    require(receipt["tool"]==tool_identity(),"runtime-privacy-tool-drift")
    require(type(receipt["provided_root_count"]) is int and
            1<=receipt["provided_root_count"]<=scanner.MAX_ROOTS,"runtime-privacy-root-count")
    files=receipt["files"]
    require(isinstance(files,list) and len(files)==len(expected),"runtime-privacy-receipt-coverage")
    seen=set()
    for row in files:
        keys(row,"name bytes sha256 file_backed_sections counts total_distinct_hits")
        name=row["name"]
        require(isinstance(name,str) and name in expected and name not in seen and
                type(row["bytes"]) is int and
                {k:row[k] for k in ("name","bytes","sha256")}==expected[name],"runtime-privacy-receipt-identity")
        seen.add(name)
        require(type(row["file_backed_sections"]) is int and 1<=row["file_backed_sections"]<=96 and
                type(row["total_distinct_hits"]) is int and row["total_distinct_hits"]==0,
                "runtime-privacy-receipt-counts")
        keys(row["counts"]," ".join(scanner.ENCODINGS))
        for enc in scanner.ENCODINGS:
            keys(row["counts"][enc]," ".join(scanner.CLASSES))
            require(all(count(v) and v==0 for v in row["counts"][enc].values()),
                    "runtime-privacy-receipt-hit")
    require(seen==set(expected) and [r["name"] for r in files]==sorted(seen),
            "runtime-privacy-receipt-coverage")
    return expected

def verify_receipt(receipt_path, receipt_sha, manifest_sha, runtime, rows):
    """Admission: read only; never trust a draft or produce approval."""
    path=clean_path(receipt_path)
    runtime=plain_dir(runtime)
    require(path.name==RECEIPT_NAME and runtime.name=="runtime" and path.parent==runtime.parent,
            "runtime-privacy-receipt-root")
    raw=read_file(path,MAX_META)
    require(hash_bytes(raw)==digest(receipt_sha),"runtime-privacy-review-receipt-pin")
    receipt=decode(raw)
    expected=validate_receipt(receipt,manifest_sha,rows)
    runtime_exact(runtime,expected)
    for name in sorted(expected):read_runtime_file(runtime,expected[name])
    runtime_exact(runtime,expected)
    require(hash_bytes(read_file(path,MAX_META))==receipt_sha and receipt["tool"]==tool_identity(),
            "runtime-privacy-verifier-drift")
    return {"receipt_sha256":receipt_sha,"tool":receipt["tool"],"scope":SCOPE}

def emit_receipt(manifest, manifest_sha, runtime, roots):
    manifest=clean_path(manifest)
    path=manifest.parent/RECEIPT_NAME
    require(not path.exists() and not path.is_symlink(),"runtime-privacy-fresh-receipt")
    result=create_receipt(manifest,manifest_sha,runtime,roots)
    raw=encoded(result)
    require(len(raw)<=MAX_META,"runtime-privacy-receipt-size")
    # Write only a freshly and exclusively created receipt after all gates pass.
    fd=os.open(path,os.O_WRONLY|os.O_CREAT|os.O_EXCL|getattr(os,"O_BINARY",0),0o600)
    try:
        with os.fdopen(fd,"wb") as file:
            file.write(raw);file.flush();os.fsync(file.fileno())
    except Exception:
        path.unlink(missing_ok=True)
        raise ValueError("runtime-privacy-receipt-write") from None
    return hash_bytes(raw)

def main(argv):
    # Fixed operands and fixed generic errors: never echo caller paths or root values.
    require(len(argv) in (4,5),"runtime-privacy-usage")
    command, manifest, sha, runtime=argv[:4]
    if command=="emit":
        require(len(argv)==4,"runtime-privacy-usage")
        result=emit_receipt(manifest,sha,runtime,root_list(os.environ.get(scanner.ROOT_ENV)))
        print(json.dumps({"status":"receipt_emitted_for_supplied_markers","receipt_sha256":result}))
    elif command=="verify":
        require(len(argv)==5,"runtime-privacy-usage")
        manifest,rows=manifest_info(manifest,sha)
        verify_receipt(manifest.parent/RECEIPT_NAME,argv[4],sha,matching_root(runtime,manifest),list(rows.values()))
        print(json.dumps({"status":"receipt_verified_not_approval"}))
    else:
        raise ValueError("runtime-privacy-usage")

if __name__=="__main__":
    try:
        main(sys.argv[1:])
    except Exception:
        print(json.dumps({"status":"blocked","reason":"runtime-privacy-preflight-refused"}))
        raise SystemExit(1)
