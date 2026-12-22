"""Fixed FFmpeg 8.1.4 source acquisition/verification; default prints plan.
The GPG signature is checked against the documented exact primary fingerprint.
No alternate URLs, arbitrary package lookup, target binaries, or execution.
"""
import argparse,hashlib,json,pathlib,re,subprocess,tempfile,shutil,os
FINGERPRINT="FCF986EA15E6E293A5644F10B4322F04D67658D8"
BASE="https://ffmpeg.org/"
PINS={
 "ffmpeg-8.1.4.tar.xz":("releases/ffmpeg-8.1.4.tar.xz",11782376,"8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac"),
 "ffmpeg-8.1.4.tar.xz.asc":("releases/ffmpeg-8.1.4.tar.xz.asc",520,"d794de75a9c52410b1c4bcebcd71ce1605e1745abcd210c3ffeb346f4ddce819"),
 "ffmpeg-devel.asc":("ffmpeg-devel.asc",1709,"397b3becedcd5a98769967ff1ff8501ddc89f8368b8f766e4701377d7dbaabe5"),
}
def verify(root):
    root=pathlib.Path(root).resolve(strict=True)
    for name,(url,size,digest) in PINS.items():
        p=root/name
        if not p.is_file() or p.is_symlink() or p.stat().st_size!=size:raise ValueError("pinned-source-size")
        with p.open("rb") as f:actual=hashlib.file_digest(f,"sha256").hexdigest()
        if actual!=digest:raise ValueError("pinned-source-sha")
    with tempfile.TemporaryDirectory(prefix="ffmpeg-public-key-",dir=root.parent) as tmp:
        args=["gpg","--homedir",tmp,"--batch","--no-autostart","--no-auto-key-retrieve","--no-auto-check-trustdb"]
        # The public-key-only keyring is made by dearmoring the exact pinned
        # key, not invoking a secret-key import or a private agent.
        keyring=pathlib.Path(tmp)/"release-key.gpg"
        subprocess.run([*args,"--dearmor","--output",str(keyring),str(root/"ffmpeg-devel.asc")],capture_output=True,check=True)
        args.extend(["--no-default-keyring","--keyring",str(keyring)])
        keys=subprocess.check_output([*args,"--with-colons","--fingerprint","--list-keys"],text=True)
        fingerprints=[line.split(":")[9] for line in keys.splitlines() if line.startswith("fpr:")]
        if FINGERPRINT not in fingerprints:raise ValueError("unexpected-public-key")
        result=subprocess.run([*args,"--status-fd=1","--verify",str(root/"ffmpeg-8.1.4.tar.xz.asc"),str(root/"ffmpeg-8.1.4.tar.xz")],capture_output=True,check=True,text=True)
        status=result.stdout.splitlines()
        sig=[line.split() for line in status if line.startswith("[GNUPG:] VALIDSIG ")]
        if len(sig)!=1 or not (sig[0][2]==FINGERPRINT or sig[0][-1]==FINGERPRINT):raise ValueError("unexpected-signature")
        if any(re.search(r"\b(BADSIG|ERRSIG|REVKEYSIG|EXPKEYSIG)\b",line) for line in status):raise ValueError("invalid-signature")
    return {"fingerprint":FINGERPRINT,"signature_verified":True,"inputs":{n:{"bytes":size,"sha256":digest} for n,(_,size,digest) in PINS.items()}}
def main():
    p=argparse.ArgumentParser(description=__doc__)
    mode=p.add_mutually_exclusive_group()
    mode.add_argument("--fetch",type=pathlib.Path,help="fresh private directory; separate authorization required")
    mode.add_argument("--verify-existing",type=pathlib.Path)
    args=p.parse_args()
    if args.verify_existing:
        report=verify(args.verify_existing)
    elif args.fetch:
        root=args.fetch
        if not root.is_absolute() or root.exists() or root.is_symlink():raise ValueError("fresh absolute source directory required")
        root.mkdir(mode=0o700)
        try:
            for name,(loc,size,digest) in PINS.items():
                dest=root/name
                r=subprocess.run(["curl","-fsS","--proto","=https","--tlsv1.2","--max-time","120",
                    "--max-filesize",str(size),BASE+loc,"-o",str(dest),"-w","%{http_code}"],capture_output=True,check=True)
                if r.stdout!=b"200":raise ValueError("unexpected-upstream-status")
            report=verify(root)
        except BaseException:
            shutil.rmtree(root)
            raise
    else:
        report={"state":"planned-no-network","source_version":"8.1.4","fingerprint":FINGERPRINT,
             "inputs":{n:{"url":BASE+loc,"bytes":size,"sha256":digest} for n,(loc,size,digest) in PINS.items()}}
    print(json.dumps(report,indent=2,sort_keys=True))
if __name__=="__main__":main()
