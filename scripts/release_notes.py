#!/usr/bin/env python3
"""Notes of a version for its GitHub release, taken from CHANGELOG.md.

    python scripts/release_notes.py v7.0.0 [--out notes.md]

Rustudio shows the same text before an update: French first, then what follows « ### English ».
"""
import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def notes(version, text):
    section = re.search(rf"^## {re.escape(version)}\b[^\n]*\n(.*?)(?=^## |\Z)", text, re.S | re.M)
    if not section:
        sys.exit(f"CHANGELOG.md says nothing about {version}")
    french, english, rest = section[1].partition("### English")
    if not english or not french.strip() or not rest.strip():
        sys.exit(f"{version} must be told in French, then in English after « ### English »")
    return f"> [English version below](#english)\n\n{french.strip()}\n\n{english}\n\n{rest.strip()}\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("tag")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    text = notes(args.tag.removeprefix("v"), ROOT.joinpath("CHANGELOG.md").read_text(encoding="utf-8"))
    if args.out:
        args.out.write_text(text, encoding="utf-8", newline="\n")
    else:
        sys.stdout.reconfigure(encoding="utf-8")
        sys.stdout.write(text)


if __name__ == "__main__":
    main()
