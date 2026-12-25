#!/usr/bin/env python3
"""Asks Windows what it finds in the title bar of a window nobody sees, while its views are kept as they are.

    python scripts/check-window.py
"""
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# Places of the usual window, 1120 x 720.
EXPECTED = {
    "30,24": "title bar",
    "90,24": "page",
    "620,24": "title bar",
    "10,300": "title bar",
    "1110,300": "title bar",
    "500,710": "title bar",
    "400,300": "page",
    "1000,24": "minimize",
    "1050,24": "maximize",
    "1100,24": "close",
}

with tempfile.TemporaryDirectory() as folder:
    run = ["cargo", "run", "--locked", "-p", "rustudio-app", "--features", "capture", "--", "--capture", folder]
    subprocess.run([*run, "outputs", "dark", "en", *(f"part:{at}" for at in EXPECTED)], cwd=ROOT, check=True)
    lines = (Path(folder) / "outputs-dark-en.parts.txt").read_text(encoding="utf-8").splitlines()
found = dict(line.split(" ", 1) for line in lines)
wrong = [f"{at}: {found.get(at)} instead of {part}" for at, part in EXPECTED.items() if found.get(at) != part]
if wrong:
    sys.exit("\n".join(wrong))
print("The window can be moved, and its buttons answer.")
