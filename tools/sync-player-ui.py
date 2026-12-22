#!/usr/bin/env python3
"""Mirror NuvioDesktop's player HUD (player-ui/) into apps/desktop/player-ui/.

The files are read with `git show <ref>:<path>` from a NuvioDesktop checkout, so the
reference repository is never modified and its working tree state does not matter.
Files are written byte-for-byte (no edits to controls.js or any other file), and the
resolved commit SHA is recorded in apps/desktop/player-ui/.upstream-sha. Port-owned
port-overlays.{js,css} files are left untouched.

The JetBrains Sans fonts used by the HUD are mirrored into apps/desktop/ui/public/fonts/
so the loopback player server can serve them under fonts/ (as NuvioDesktop does).

Usage:
    python tools/sync-player-ui.py [--repo PATH] [--ref upstream/Dev] [--check]
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from pathlib import Path

PLAYER_UI_DIR = "composeApp/src/desktopMain/resources/player-ui"
PLAYER_UI_FILES = (
    "controls.css",
    "controls.html",
    "controls.js",
    "loading-indicator.js",
    "party.css",
    "party.js",
)
# Port-owned overlay files are intentionally not mirrored and must never be overwritten or
# deleted by this script: PlayerUiServer injects them into the served controls page.
PORT_OWNED_FILES = (
    "port-overlays.css",
    "port-overlays.js",
)
FONT_DIR = "composeApp/src/commonMain/composeResources/font"
FONT_FILES = (
    "jetbrains_sans_regular.ttf",
    "jetbrains_sans_semibold.ttf",
    "jetbrains_sans_bold.ttf",
)

ROOT = Path(__file__).resolve().parent.parent
PLAYER_UI_TARGET = ROOT / "apps" / "desktop" / "player-ui"
FONTS_TARGET = ROOT / "apps" / "desktop" / "ui" / "public" / "fonts"
SHA_FILE = PLAYER_UI_TARGET / ".upstream-sha"


def default_repo() -> Path:
    env = os.environ.get("NUVIO_DESKTOP_REPO")
    if env:
        return Path(env)
    return ROOT.parent / "NuvioDesktop"


def git(repo: Path, *args: str) -> bytes:
    result = subprocess.run(
        ["git", "-C", str(repo), *args],
        check=False,
        capture_output=True,
    )
    if result.returncode != 0:
        message = result.stderr.decode("utf-8", "replace").strip()
        raise SystemExit(f"git {' '.join(args)} failed: {message}")
    return result.stdout


def read_blob(repo: Path, sha: str, path: str) -> bytes:
    return git(repo, "show", f"{sha}:{path}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--repo", type=Path, default=default_repo(), help="NuvioDesktop checkout (read-only)")
    parser.add_argument("--ref", default="upstream/Dev", help="git ref to mirror (default: upstream/Dev)")
    parser.add_argument("--check", action="store_true", help="only report whether the mirror is up to date")
    args = parser.parse_args()

    repo: Path = args.repo
    if not (repo / ".git").exists():
        raise SystemExit(f"NuvioDesktop checkout not found at {repo} (use --repo or NUVIO_DESKTOP_REPO)")

    sha = git(repo, "rev-parse", "--verify", f"{args.ref}^{{commit}}").decode().strip()
    outputs: dict[Path, bytes] = {}
    assert not set(PORT_OWNED_FILES) & set(PLAYER_UI_FILES)
    for name in PLAYER_UI_FILES:
        outputs[PLAYER_UI_TARGET / name] = read_blob(repo, sha, f"{PLAYER_UI_DIR}/{name}")
    for name in FONT_FILES:
        outputs[FONTS_TARGET / name] = read_blob(repo, sha, f"{FONT_DIR}/{name}")
    outputs[SHA_FILE] = f"{sha}\n".encode()

    stale = [path for path, data in outputs.items() if not path.is_file() or path.read_bytes() != data]
    if args.check:
        for path in stale:
            print(f"out of date: {path.relative_to(ROOT).as_posix()}")
        print(f"upstream {args.ref} = {sha}; {len(stale)} file(s) differ")
        return 1 if stale else 0

    for path, data in outputs.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        if path in stale:
            path.write_bytes(data)
            print(f"wrote {path.relative_to(ROOT).as_posix()} ({len(data)} bytes)")
    print(f"player-ui mirrored from {args.ref} @ {sha} ({len(stale)} file(s) updated)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
