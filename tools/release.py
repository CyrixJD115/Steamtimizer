#!/usr/bin/env python3
"""Steamtimizer releases: version bump, CHANGELOG sections and release notes (GitHub releases only).

  tools/release.py prepare 0.2.0 [--commit]   bump app/Cargo.toml + Cargo.lock, turn the Unreleased CHANGELOG sections
                                              into "## [0.2.0] - <today>"; --commit also commits and tags v0.2.0 locally
                                              (it never pushes: pushing the tag is what publishes)
  tools/release.py notes 0.2.0                that version's CHANGELOG section (GitHub release notes)
  tools/release.py version                    the version in app/Cargo.toml

Standard library only, so CI needs nothing installed.
"""

from __future__ import annotations

import argparse
import datetime as dt
import re
import subprocess
import sys
from pathlib import Path
from typing import NoReturn

ROOT = Path(__file__).resolve().parent.parent
CARGO = ROOT / "app" / "Cargo.toml"
LOCK = ROOT / "app" / "Cargo.lock"
CHANGELOG = ROOT / "CHANGELOG.md"
CRATES = ("steamtimizer", "steamtimizer-core")
SEMVER = re.compile(r"^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$")
VERSION_HEADING = re.compile(r"^## \[(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)\]")


def die(msg: str) -> NoReturn:
    print(f"error: {msg}", file=sys.stderr)
    sys.exit(1)


def cargo_version() -> str:
    m = re.search(r'^\[workspace\.package\][^\[]*?^version\s*=\s*"([^"]+)"', CARGO.read_text(), re.M | re.S)
    if not m:
        die(f"no [workspace.package] version in {CARGO}")
    return m.group(1)


def set_cargo_version(new: str) -> None:
    text = CARGO.read_text()
    text, n = re.subn(r'(^\[workspace\.package\][^\[]*?^version\s*=\s*")[^"]+(")', rf"\g<1>{new}\g<2>", text, count=1, flags=re.M | re.S)
    if n != 1:
        die("could not update the version in app/Cargo.toml")
    CARGO.write_text(text)
    lock = LOCK.read_text()
    for crate in CRATES:
        lock, n = re.subn(rf'(\[\[package\]\]\nname = "{re.escape(crate)}"\nversion = ")[^"]+(")', rf"\g<1>{new}\g<2>", lock)
        if n != 1:
            die(f"could not update {crate} in app/Cargo.lock")
    LOCK.write_text(lock)


def section(version: str, text: str | None = None) -> str:
    """The body of `## [version]` up to the next version heading."""
    lines = (text if text is not None else CHANGELOG.read_text()).splitlines()
    start = next((i for i, l in enumerate(lines) if (m := VERSION_HEADING.match(l)) and m.group(1) == version), None)
    if start is None:
        die(f'CHANGELOG.md has no "## [{version}]" section: run `tools/release.py prepare {version}` first')
    end = next((i for i in range(start + 1, len(lines)) if VERSION_HEADING.match(lines[i])), len(lines))
    return "\n".join(lines[start + 1 : end]).strip() + "\n"


def promote_unreleased(version: str, today: str) -> None:
    """Everything above the first version heading becomes `## [version] - today`, its headings one level down."""
    lines = CHANGELOG.read_text().splitlines()
    first = next((i for i, l in enumerate(lines) if l.startswith("## ")), None)
    if first is None or VERSION_HEADING.match(lines[first]):
        die("CHANGELOG.md has no Unreleased section to release")
    end = next((i for i in range(first, len(lines)) if VERSION_HEADING.match(lines[i])), len(lines))
    body = []
    for l in lines[first:end]:
        if m := re.match(r"^## Unreleased:\s*(.+)$", l):
            body.append(f"### {m.group(1)}")
        elif re.match(r"^## \[?Unreleased\]?\s*$", l):
            body.append("### Earlier changes")
        elif l.startswith("#"):
            body.append("#" + l)
        else:
            body.append(l)
    if not any(l.strip() for l in body):
        die("the Unreleased section is empty")
    new = lines[:first] + [f"## [{version}] - {today}", ""] + body + lines[end:]
    CHANGELOG.write_text("\n".join(new).rstrip() + "\n")


def git(*args: str, check: bool = True) -> str:
    r = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)
    if check and r.returncode != 0:
        die(f"git {' '.join(args)}: {r.stderr.strip()}")
    return r.stdout.strip()


def prepare(version: str, commit: bool) -> None:
    if not SEMVER.match(version):
        die(f"{version} is not a version like 0.3.0 or 0.3.0-beta.1")
    tag = f"v{version}"
    if git("tag", "--list", tag):
        die(f"tag {tag} already exists")
    if git("status", "--porcelain", "--untracked-files=no"):
        die("commit or stash your changes first (tracked files are modified)")
    old = cargo_version()
    if old != version:
        set_cargo_version(version)
    promote_unreleased(version, dt.date.today().isoformat())
    print(f"Version {old} -> {version}; CHANGELOG.md now has [{version}].\n")
    print(section(version))
    if commit:
        git("add", str(CARGO), str(LOCK), str(CHANGELOG))
        git("commit", "-m", f"Release {tag}")
        git("tag", "-a", tag, "-m", f"Steamtimizer {version}")
        print(f"Committed and tagged {tag}. Publish it with:\n  git push origin HEAD {tag}")
    else:
        print(f"Check `git diff`, then:\n  git commit -am 'Release {tag}' && git tag -a {tag} -m 'Steamtimizer {version}'\n  git push origin HEAD {tag}")


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("prepare", help="bump the version and promote the Unreleased CHANGELOG sections")
    p.add_argument("version")
    p.add_argument("--commit", action="store_true", help="also commit and create the tag (never pushes)")
    n = sub.add_parser("notes", help="print a version's release notes")
    n.add_argument("version")
    sub.add_parser("version", help="print the version in app/Cargo.toml")
    a = ap.parse_args()
    if a.cmd == "prepare":
        prepare(a.version.removeprefix("v"), a.commit)
    elif a.cmd == "notes":
        v = a.version.removeprefix("v")
        sys.stdout.write(section(v))
    else:
        print(cargo_version())


if __name__ == "__main__":
    main()
