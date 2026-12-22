#!/usr/bin/env python3
"""Builds the headphone library from a checkout of AutoEq (MIT, https://github.com/jaakkopasanen/AutoEq).

    git clone --depth 1 --filter=blob:none --no-checkout https://github.com/jaakkopasanen/AutoEq autoeq
    git -C autoeq sparse-checkout set --no-cone '/results/**/*ParametricEQ.txt' '/results/README.md'
    git -C autoeq checkout
    python scripts/headphones.py autoeq

Only the measurement AutoEq recommends for each model is kept. The format is read by
crates/core/src/headphones.rs:

    u8 source count, then for each: u8 length, name
    u16 model count, then for each, sorted by name: u8 length, name, u8 source, u8 band count,
        then for each band: u8 shape (0 bell, 1 low shelf, 2 high shelf), u16 Hz, i16 hundredths of dB, u16 hundredths of Q
"""
import os
import re
import struct
import subprocess
import sys
from pathlib import Path, PurePosixPath
from urllib.parse import unquote

SHAPES = {"PK": 0, "LSC": 1, "HSC": 2}
FILTER = re.compile(r"Filter \d+: ON (PK|LSC|HSC) Fc ([\d.]+) Hz Gain (-?[\d.]+) dB Q ([\d.]+)")


def text(value: str) -> bytes:
    raw = value.encode()
    assert len(raw) < 256, value
    return bytes([len(raw)]) + raw


def main() -> None:
    root = Path(sys.argv[1]).resolve()
    # Some paths are longer than what Windows accepts by default.
    files = Path("\\\\?\\" + str(root)) if os.name == "nt" else root
    index = subprocess.run(["git", "-C", str(root), "show", "HEAD:results/README.md"], capture_output=True, check=True)
    models, sources = [], []
    for name, link in re.findall(r"^- \[(.+?)\]\(\./(.+)\)$", index.stdout.decode(), re.M):
        folder = PurePosixPath(unquote(link))
        file = files.joinpath("results", *folder.parts, f"{folder.name} ParametricEQ.txt")
        source = folder.parts[0]
        bands = [(SHAPES[s], float(hz), float(db), float(q)) for s, hz, db, q in FILTER.findall(file.read_text())]
        assert bands and len(bands) <= 10, name
        if source not in sources:
            sources.append(source)
        models.append((name, sources.index(source), [b for b in bands if abs(b[2]) >= 0.05]))
    models.sort(key=lambda m: m[0].casefold())
    out = bytearray([len(sources)]) + b"".join(map(text, sources)) + struct.pack("<H", len(models))
    for name, source, bands in models:
        out += text(name) + bytes([source, len(bands)])
        for shape, hz, db, q in bands:
            out += struct.pack("<BHhH", shape, round(hz), round(db * 100), round(q * 100))
    target = Path(__file__).resolve().parent.parent / "crates/core/data/headphones.bin"
    target.write_bytes(out)
    commit = subprocess.run(["git", "-C", str(root), "rev-parse", "HEAD"], capture_output=True, check=True)
    print(f"{len(models)} models, {len(sources)} sources, {len(out)} bytes, AutoEq {commit.stdout.decode().strip()}")


main()
