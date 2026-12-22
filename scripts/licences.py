#!/usr/bin/env python3
"""Licences of everything Rustudio is made of, as one text delivered with it.

    python scripts/licences.py              writes the text on the standard output
    python scripts/licences.py --out FILE   writes it into a file

Fails when a library has a licence that is not in KNOWN: read it before adding it there. Rustudio is
under the MIT licence and must stay free to use, change and share.
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PROGRAMS = {"rustudio-app", "rustudio-agent", "rustudio-engine", "rustudio-apo"}

APACHE = "Apache-2.0"
# Accepted licences, the preferred one first, and a phrase that recognises their text. The Apache
# licence is the same text for everybody: a library that offers it adds one line instead of one page.
KNOWN = {
    APACHE: "terms and conditions for use, reproduction, and distribution",
    "MIT": "permission is hereby granted, free of charge",
    "Zlib": "this software is provided 'as-is'",
    "BSD-2-Clause": "redistribution and use in source and binary forms",
    "BSD-3-Clause": "redistribution and use in source and binary forms",
    "ISC": "permission to use, copy, modify, and/or distribute this software",
    "Unicode-3.0": "unicode license v3",
}

MIT = """MIT License

Copyright (c) {authors}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""

# What does not come from a library: name, use, address, file of the licence.
OTHERS = [
    ("DeepFilterNet3 and dfn3_rs", "the neural network of the precise noise reduction and its code",
     "https://github.com/Rikorose/DeepFilterNet\nhttps://github.com/TanixLu/dfn3_rs",
     "crates/deepfilter/LICENSE-DeepFilterNet"),
    ("AutoEq", "the corrections of headphones",
     "https://github.com/jaakkopasanen/AutoEq", "crates/core/data/LICENSE-AutoEq"),
    ("Sofia Sans", "the letters of the window",
     "https://github.com/lettersoup/Sofia-Sans", "assets/fonts/OFL.txt"),
    ("Phosphor Icons", "the icons of the window",
     "https://phosphoricons.com", "assets/icons/LICENSE"),
]


def libraries():
    """Third-party libraries inside the delivered programs. Those only used to build are left out."""
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform",
               "x86_64-pc-windows-msvc"]
    answer = subprocess.run(command, cwd=ROOT, check=True, capture_output=True)
    data = json.loads(answer.stdout)
    packages = {p["id"]: p for p in data["packages"]}
    links = {n["id"]: n["deps"] for n in data["resolve"]["nodes"]}
    todo = [i for i, p in packages.items() if p["name"] in PROGRAMS]
    known = set()
    while todo:
        one = todo.pop()
        if one not in known:
            known.add(one)
            todo += [d["pkg"] for d in links[one] if any(k["kind"] is None for k in d["dep_kinds"])]
    found = [packages[i] for i in known if packages[i]["source"]]
    return sorted(found, key=lambda p: (p["name"].lower(), p["version"]))


def chosen(library):
    """Licences to respect: one for each part of an expression joined by AND."""
    expression = (library["license"] or "").replace("/", " OR ")
    licences = []
    for part in re.split(r"\s+AND\s+", expression):
        offered = re.findall(r"[\w.+-]+", part)
        licence = next((name for name in KNOWN if name in offered), None)
        if licence is None:
            sys.exit(f"{library['name']} {library['version']}: unknown licence “{expression}”")
        licences.append(licence)
    return licences


def plain(text):
    return re.sub(r"\s+", " ", text).lower().replace("‘", "'").replace("’", "'")


def written(library, licence):
    """Text of a licence as its library gives it."""
    folder = Path(library["manifest_path"]).parent
    for file in sorted(folder.iterdir()):
        if file.is_file() and re.match(r"licen[sc]e|copying|copyright", file.name, re.I):
            text = file.read_text(encoding="utf-8", errors="replace")
            if KNOWN[licence] in plain(text):
                return tidy(text)
    return None


def tidy(text):
    lines = [line.rstrip() for line in text.replace("\f", "\n").strip("\ufeff\r\n").splitlines()]
    return "\n".join(lines).strip("\n")


def notice(library):
    folder = Path(library["manifest_path"]).parent
    files = [f for f in folder.iterdir() if f.is_file() and f.name.lower().startswith("notice")]
    return tidy(files[0].read_text(encoding="utf-8")) if files else None


def text():
    title = lambda name: f"{'=' * 78}\n{name}\n{'=' * 78}"
    parts = [title("Rustudio"), tidy((ROOT / "LICENSE").read_text(encoding="utf-8")),
             "Rustudio contains the work of others. Thank you to all of them."]
    for name, use, address, file in OTHERS:
        parts += [title(f"{name}: {use}\n{address}"), tidy((ROOT / file).read_text(encoding="utf-8"))]

    apache, shared, texts = None, ["std (standard library of Rust)"], {}
    for library in libraries():
        name = f"{library['name']} {library['version']}"
        for licence in chosen(library):
            given = written(library, licence)
            if licence == APACHE:
                shared.append(name)
                apache = apache or given
                if (words := notice(library)) is not None:
                    texts.setdefault(words, []).append(name)
                continue
            if given is None and licence != "MIT":
                sys.exit(f"{name}: no text for the licence {licence}")
            authors = ", ".join(re.sub(r"\s*<.*?>", "", a) for a in library["authors"])
            texts.setdefault(given or MIT.format(authors=authors), []).append(name)
    parts += [title("Under the Apache licence 2.0:\n" + "\n".join(shared)), apache]
    for words, names in sorted(texts.items(), key=lambda item: item[1][0].lower()):
        parts += [title("\n".join(names)), words]
    return "\n\n".join(parts) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path)
    out = parser.parse_args().out
    if out:
        out.write_text(text(), encoding="utf-8", newline="\r\n")
    else:
        sys.stdout.reconfigure(encoding="utf-8")
        sys.stdout.write(text())
