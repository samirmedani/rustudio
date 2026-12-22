#!/usr/bin/env python3
"""Everything a change has to pass before it is proposed: format, lints, tests, nothing personal.

    python scripts/check.py
"""
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
STEPS = [
    ["cargo", "fmt", "--all", "--check"],
    ["cargo", "clippy", "--locked", "--workspace", "--all-targets", "--", "-D", "warnings"],
    ["cargo", "clippy", "--locked", "-p", "rustudio-app", "--features", "capture", "--", "-D", "warnings"],
    ["cargo", "test", "--locked", "--workspace"],
    [sys.executable, "scripts/leakscan.py"],
]

for step in STEPS:
    print("\n>", " ".join(step), flush=True)
    if subprocess.run(step, cwd=ROOT).returncode != 0:
        sys.exit("\nThis step does not pass: " + " ".join(step))
print("\nEverything passes.")
