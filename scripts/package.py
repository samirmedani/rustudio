#!/usr/bin/env python3
"""Builds what is published for a version, on Windows:

    Rustudio-Setup.exe   setup program: the window of Rustudio with the archive behind it
    Rustudio.zip         what an installed Rustudio downloads to update itself
    Rustudio.sha256      digests of both, the archive first

    python scripts/package.py                    into dist/
    python scripts/package.py --tag v7.0.0       refuses to go on if the version is another one
    python scripts/package.py --version 7.0.1    another number on the same code, to test an update
"""
import argparse
import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import zipfile
from contextlib import contextmanager
from pathlib import Path

import licences

ROOT = Path(__file__).resolve().parent.parent
APP = "Rustudio.exe"
PROGRAMS = [APP, "rustudio-agent.exe", "rustudio-engine.exe", "rustudio_apo.dll"]
CRATES = ["rustudio-app", "rustudio-agent", "rustudio-engine", "rustudio-apo"]
# Rustudio 6 refuses an archive without this file. Rustudio 7 never installs it.
FOR_VERSION_6 = ("rustudio_micro_apo.dll", "Rustudio 6 looks for this file before it installs a newer version.\n")
# End of a zip archive. Rustudio looks for it at its own end to know that it is a setup program.
END_OF_ZIP = b"PK\x05\x06"
TAIL = 1 << 16


def digest(data):
    return hashlib.sha256(data).hexdigest()


def version():
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    return re.search(r'^version = "(.+)"$', text, re.M).group(1)


@contextmanager
def numbered(other):
    """Gives the code another version for the time of a build."""
    files = [ROOT / "Cargo.toml", ROOT / "Cargo.lock"]
    before = [f.read_bytes() for f in files]
    try:
        if other:
            text = before[0].decode().replace(f'version = "{version()}"', f'version = "{other}"', 1)
            files[0].write_text(text, encoding="utf-8", newline="\n")
            subprocess.run(["cargo", "update", "--workspace"], cwd=ROOT, check=True)
        yield
    finally:
        for file, content in zip(files, before):
            if file.read_bytes() != content:
                file.write_bytes(content)


def build():
    """Compiles the programs and returns their folder."""
    variables = dict(os.environ)
    kits = Path(os.environ.get("ProgramFiles(x86)", "C:/Program Files (x86)"), "Windows Kits/10/bin")
    compilers = sorted(kits.glob("10.*/x64/fxc.exe"), key=lambda p: [int(n) for n in p.parts[-3].split(".")])
    if compilers:
        # GPUI compiles its shaders and does not find every Windows SDK by itself.
        variables.setdefault("GPUI_FXC_PATH", str(compilers[-1]))
    command = ["cargo", "build", "--release", "--locked"]
    for crate in CRATES:
        command += ["-p", crate]
    subprocess.run(command, cwd=ROOT, env=variables, check=True)
    return Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "release"


def archive(files):
    """The same files always make the same archive."""
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as target:
        for name, content in sorted(files.items()):
            entry = zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            target.writestr(entry, content)
    return out.getvalue()


def check(app, packed, setup, number):
    """Reads everything again as Rustudio does before it installs a version."""
    assert END_OF_ZIP not in app[-TAIL:], f"{APP} alone would be taken for a setup program"
    for whole in packed, setup:
        with zipfile.ZipFile(io.BytesIO(whole)) as found:
            manifest = json.loads(found.read("manifest.json"))
            assert manifest["version"] == number
            assert set(found.namelist()) == {*manifest["files"], "manifest.json"}
            for name, expected in manifest["files"].items():
                assert digest(found.read(name)) == expected, name


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=ROOT / "dist")
    parser.add_argument("--tag")
    parser.add_argument("--version")
    asked = parser.parse_args()
    if asked.tag and asked.tag != f"v{version()}":
        sys.exit(f"The tag is {asked.tag}, the version of the code {version()}.")

    with numbered(asked.version):
        number = version()
        programs = build()
        files = {name: (programs / name).read_bytes() for name in PROGRAMS}
        files["Licences.txt"] = licences.text().replace("\n", "\r\n").encode()
    files[FOR_VERSION_6[0]] = FOR_VERSION_6[1].encode()
    manifest = {"version": number, "files": {name: digest(files[name]) for name in sorted(files)}}
    files["manifest.json"] = json.dumps(manifest, indent=2).encode()

    packed = archive(files)
    setup = files[APP] + packed
    check(files[APP], packed, setup, number)
    shutil.rmtree(asked.out, ignore_errors=True)
    asked.out.mkdir(parents=True)
    # An installed Rustudio reads the first line: the archive comes first.
    published = {"Rustudio.zip": packed, "Rustudio-Setup.exe": setup}
    lines = "".join(f"{digest(content)}  {name}\n" for name, content in published.items())
    for name, content in {**published, "Rustudio.sha256": lines.encode()}.items():
        (asked.out / name).write_bytes(content)
    print(f"Rustudio {number}")
    for name in PROGRAMS + ["Licences.txt"]:
        print(f"  {len(files[name]) / 1e6:6.2f} MB  {name}")
    for name, content in published.items():
        print(f"{len(content) / 1e6:8.2f} MB  {name}")


if __name__ == "__main__":
    main()
