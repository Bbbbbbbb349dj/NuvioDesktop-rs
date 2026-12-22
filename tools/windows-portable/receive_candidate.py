"""Fetch one upstream libmpv release for an explicitly requested ephemeral diagnostic.

The destination must be a fresh, empty direct subdirectory of this job's private
runner scratch. No token, user input URL, mirror, unzip, install or execution.
"""
import argparse
import hashlib
import http.client
import os
from pathlib import Path
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

from candidate_probe import OFFICIAL_URL, exact, guard_env, plain
from static_provider import RELEASE

class Refused(ValueError):
    pass

def need(ok, msg):
    if not ok:
        raise Refused(msg)

class AssetRedirect(urllib.request.HTTPRedirectHandler):
    def __init__(self):
        self.seen = 0

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        parsed = urllib.parse.urlsplit(newurl)
        need(self.seen == 0 and req.full_url == OFFICIAL_URL and code in (301, 302, 303, 307, 308)
             and parsed.scheme == "https" and parsed.netloc == "release-assets.githubusercontent.com"
             and parsed.fragment == "" and re.fullmatch(r"/github-production-release-asset/[0-9]+/[a-fA-F0-9-]+", parsed.path),
             "unexpected-upstream-redirect")
        self.seen += 1
        # Construct a second request from scratch; never forward credentials/referrer.
        return urllib.request.Request(newurl, headers={"Accept":"application/octet-stream","User-Agent":"Nuvio-native-runtime-check/1"})

def receive(opener, redirect, out, *, digest, size):
    need(out.is_dir() and not tuple(out.iterdir()), "destination-not-empty")
    temp = out / (RELEASE.name + ".partial")
    final = out / RELEASE.name
    request = urllib.request.Request(OFFICIAL_URL, headers={"Accept":"application/octet-stream","User-Agent":"Nuvio-native-runtime-check/1"})
    try:
        with opener.open(request, timeout=60) as response:
            where = urllib.parse.urlsplit(response.geturl())
            need(response.status == 200 and ((redirect.seen == 0 and response.geturl() == OFFICIAL_URL)
                or (redirect.seen == 1 and where.scheme == "https" and where.netloc == "release-assets.githubusercontent.com")),
                "unexpected-upstream-response")
            declared = response.headers.get("Content-Length")
            need(declared is None or declared == str(size), "upstream-length-drift")
            need(response.headers.get("Content-Encoding","identity").casefold() == "identity", "unexpected-upstream-encoding")
            h = hashlib.sha256(); n = 0
            with temp.open("xb") as f:
                while data := response.read(min(1024 * 1024, size - n + 1)):
                    n += len(data)
                    need(n <= size, "upstream-overflow")
                    h.update(data)
                    f.write(data)
            need(n == size and h.hexdigest() == digest, "upstream-identity-drift")
        exact(temp, digest)
        need(not final.exists(), "unexpected-output")
        temp.rename(final)
        exact(final, digest)
        return final
    finally:
        temp.unlink(missing_ok=True)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--diagnostic-only", action="store_true")
    parser.add_argument("--directory", type=Path, required=True)
    opt = parser.parse_args()
    guard_env(os.environ, sys.platform, opt.diagnostic_only)
    scratch=plain(Path(os.environ["RUNNER_TEMP"]))
    out=plain(opt.directory)
    need(out.name == "provider" and out.parent.parent == scratch and re.fullmatch(r"nuvio-portable-probe-[0-9a-f]{32}",out.parent.name), "not-dedicated-scratch")
    need(RELEASE.name == OFFICIAL_URL.rsplit("/", 1)[1] and RELEASE.size == 68181259 and
         RELEASE.sha256 == "8a01b466b84188912ecbd615114039951043ad9b5d3ef05801b6754675372f8e", "release-pin-drift")
    redirect=AssetRedirect()
    receive(urllib.request.build_opener(redirect), redirect, out, digest=RELEASE.sha256, size=RELEASE.size)
    print("Exact public upstream candidate archive verified; not a redistribution approval.")

if __name__ == "__main__":
    try:
        main()
    except (ValueError,OSError,http.client.HTTPException,urllib.error.URLError):
        # Never echo signed redirect URLs, paths or query strings.
        raise SystemExit("Pinned candidate download failed; no alternate source used.")
