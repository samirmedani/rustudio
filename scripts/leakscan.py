#!/usr/bin/env python3
"""Looks for what must never be published: paths of a computer, private addresses, e-mails, serial numbers, keys, and
files that have no place in the repository.

    python scripts/leakscan.py                  every file followed by Git
    python scripts/leakscan.py --staged         what is about to be committed (.githooks/pre-commit)
    python scripts/leakscan.py --root FOLDER    a whole folder
    --deny FILE                                 other expressions, one per line, kept out of the repository

Ends with 1 when something is found.
"""
import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

RULES = [
    ("path of a computer", r"/(?:Users|home)/(?!runner/|user/|me/|you/)[A-Za-z0-9._-]+/"),
    ("path of a computer", r"[A-Za-z]:\\+Users\\+(?!(?:Public|Default|you)\b|<|%|\{|\$)[A-Za-z0-9._-]+"),
    ("private address", r"\b(?:192\.168|10\.\d{1,3}|172\.(?:1[6-9]|2\d|3[01])|100\.(?:6[4-9]|[7-9]\d|1[01]\d|12[0-7]))"
                        r"\.\d{1,3}\.\d{1,3}\b"),
    ("e-mail", r"\b[A-Za-z0-9._%+-]+@(?!users\.noreply\.github\.com\b|(?:[a-z0-9-]+\.)*example\b)[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b"),
    ("name of a computer", r"\bDESKTOP-[A-Z0-9]{7}\b"),
    ("hardware address", r"\b(?:[0-9a-f]{2}[:-]){5}[0-9a-f]{2}\b"),
    ("key", r"\b(?:gh[pousr]_[A-Za-z0-9]{30,}|sk-[A-Za-z0-9_-]{20,}|AKIA[0-9A-Z]{16})\b"),
]
FORBIDDEN = re.compile(
    r"\.(?:wav|mp3|m4a|flac|ogg|mp4|db|sqlite|pem|key|p12|pfx|zip|exe|dll|msi|pdb|log)$|(^|/)\.env|(^|/)settings\.json$",
    re.IGNORECASE)
SKIPPED = {".git", "private", "dist", "dist-next", "__pycache__", "node_modules", "target"}
TEXT = {".py", ".md", ".html", ".js", ".mjs", ".rs", ".toml", ".lock", ".ps1", ".sh", ".yml", ".yaml", ".json", ".txt",
        ".svg", ".csv", ".hlsl", ""}


def files(args):
    if args.root:
        for folder, folders, names in os.walk(args.root):
            folders[:] = [name for name in folders if name not in SKIPPED]
            for name in names:
                yield Path(folder, name).relative_to(args.root).as_posix()
        return
    command = ["git", "ls-files"]
    if args.staged:
        command = ["git", "diff", "--cached", "--name-only", "--diff-filter=ACMR"]
    for name in subprocess.run(command, capture_output=True, encoding="utf-8", check=True).stdout.splitlines():
        if name and not name.startswith("private/"):
            yield name


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--staged", action="store_true")
    parser.add_argument("--root", type=Path)
    parser.add_argument("--deny", type=Path, action="append", default=[])
    args = parser.parse_args()
    rules = [(label, re.compile(rule, re.IGNORECASE)) for label, rule in RULES]
    for path in filter(Path.exists, args.deny):
        lines = map(str.strip, path.read_text(encoding="utf-8").splitlines())
        rules += [("private word", re.compile(line, re.IGNORECASE)) for line in lines if line and not line.startswith("#")]
    found, count = 0, 0
    for name in files(args):
        count += 1
        if FORBIDDEN.search(name):
            print(f"{name}: this kind of file is not published")
            found += 1
            continue
        path = (args.root or Path()) / name
        if path.suffix.lower() not in TEXT or not path.is_file() or name == "scripts/leakscan.py":
            continue
        for number, line in enumerate(path.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            for label, rule in rules:
                if match := rule.search(line):
                    print(f"{name}:{number}: {label}: {'***' if label in ('private word', 'key') else match[0]}")
                    found += 1
    if found:
        sys.exit(f"\n{found} thing(s) that must not be published.")
    print(f"Nothing personal in {count} files.")


if __name__ == "__main__":
    main()
