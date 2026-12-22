#!/usr/bin/env python3
"""Makes the files of the identity from their sources. Only needed after a change of the drawings.

    python scripts/brand.py icons                       icon of Windows and pictures, from assets/brand/*.svg
    python scripts/brand.py fonts <SofiaSans[wght].ttf> the weights used by the window, reduced to Latin
    python scripts/brand.py logo                        name of Rustudio next to the mark

Needs Pillow, fontTools and a Chromium browser (Chrome or Edge), used without any window.
"""

import io
import math
import os
import subprocess
import sys
import tempfile
from pathlib import Path

BRAND = Path(__file__).resolve().parent.parent / "assets" / "brand"
FONTS = BRAND.parent / "fonts"
WEIGHTS = {"Regular": 400, "Medium": 500, "SemiBold": 600, "Bold": 700}
# Same drawing as `rustudio_core::look::mark`, on a square of 64.
MARK = """<mask id="slot" maskUnits="userSpaceOnUse" x="0" y="0" width="64" height="64"><path fill="#fff" d="M0 0h64v64H0z"/><path d="M36 25l6.2 12.4" stroke="#000" stroke-width="4" stroke-linecap="round"/></mask>
  <g fill="none" stroke="{color}" stroke-width="9" stroke-linecap="round">
    <path d="M17 12v40"/>
    <g mask="url(#slot)"><path d="M36 25l13.5 27"/><circle cx="36" cy="25" r="15.5" fill="{color}" stroke="none"/></g>
  </g>"""


def tile(scale, x, y, ticks):
    """The app icon, on a square of 256: the mark on a tile of rust. Large sizes show the ticks of the knob."""
    marks = ""
    if ticks:
        for angle, light in zip(range(-112, 33, 24), (0.95, 0.9, 0.8, 0.7, 0.55, 0.45, 0.35)):
            c, s = math.cos(math.radians(angle)), math.sin(math.radians(angle))
            line = f"M{36 + 19.6 * c:.2f} {25 + 19.6 * s:.2f}L{36 + 22.6 * c:.2f} {25 + 22.6 * s:.2f}"
            marks += f'\n    <path d="{line}" stroke-opacity="{light}"/>'
        marks = f'\n  <g stroke="#fff3e6" stroke-width="2.2" stroke-linecap="round">{marks}\n  </g>'
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256">
<defs>
  <radialGradient id="rust" cx=".32" cy=".12" r="1.05"><stop offset="0" stop-color="#ff8a5c"/><stop offset=".45" stop-color="#ea5f36"/><stop offset="1" stop-color="#b93a14"/></radialGradient>
  <linearGradient id="edge" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".45"/><stop offset=".35" stop-color="#fff" stop-opacity=".06"/><stop offset="1" stop-opacity=".12"/></linearGradient>
  <linearGradient id="cream" gradientUnits="userSpaceOnUse" x1="0" y1="8" x2="0" y2="56"><stop offset="0" stop-color="#fffaf2"/><stop offset="1" stop-color="#f6e6d6"/></linearGradient>
  <filter id="shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="1.6" stdDeviation="1.7" flood-color="#5a1500" flood-opacity=".45"/></filter>
</defs>
<rect x="8" y="8" width="240" height="240" rx="56" fill="url(#rust)"/>
<rect x="9.5" y="9.5" width="237" height="237" rx="54.5" fill="none" stroke="url(#edge)" stroke-width="3"/>
<g transform="translate({x} {y}) scale({scale})">
  <g filter="url(#shadow)">
  {MARK.format(color="url(#cream)")}
  </g>{marks}
</g>
</svg>
"""


def browser():
    for folder in (os.environ.get(v, "") for v in ("ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA")):
        for name in (r"Google\Chrome\Application\chrome.exe", r"Microsoft\Edge\Application\msedge.exe"):
            if folder and (Path(folder) / name).exists():
                return str(Path(folder) / name)
    sys.exit("Chrome or Edge is needed")


def picture(svg, size, folder):
    from PIL import Image

    page, shot = Path(folder) / "page.html", Path(folder) / f"{size}.png"
    drawing = svg.replace('width="256" height="256"', f'width="{size}" height="{size}"')
    page.write_text(f"<!doctype html><style>body{{margin:0}}svg{{display:block}}</style>{drawing}", encoding="utf-8")
    # The smallest window of the browser is larger than an icon: cut afterwards.
    side = max(size, 600)
    options = ["--headless=new", "--disable-gpu", "--hide-scrollbars", "--default-background-color=00000000"]
    options += [f"--user-data-dir={folder}/profile", f"--window-size={side},{side}", f"--screenshot={shot}"]
    subprocess.run([browser(), *options, page.as_uri()], check=True, capture_output=True, timeout=60)
    return Image.open(io.BytesIO(shot.read_bytes())).convert("RGBA").crop((0, 0, size, size))


def icons():
    large, small = tile(2.88, 28, 45, True), tile(3.04, 27, 31, False)
    BRAND.mkdir(parents=True, exist_ok=True)
    (BRAND / "icon.svg").write_text(large, encoding="utf-8", newline="\n")
    (BRAND / "icon-small.svg").write_text(small, encoding="utf-8", newline="\n")
    mark = MARK.format(color="currentColor")
    head = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" color="#e8603a">\n  '
    (BRAND / "mark.svg").write_text(head + mark + "\n</svg>\n", encoding="utf-8", newline="\n")
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        sizes = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
        images = [picture(small if size <= 40 else large, size, folder) for size in sizes]
        shapes = [(size, size) for size in sizes]
        images[-1].save(BRAND / "rustudio.ico", format="ICO", sizes=shapes, append_images=images[:-1])
        picture(large, 512, folder).save(BRAND / "icon.png", optimize=True)


def fonts(source):
    from fontTools import subset
    from fontTools.ttLib import TTFont
    from fontTools.varLib import instancer

    # Latin letters of Europe, and the signs the window writes.
    letters = [*range(0x20, 0x7F), *range(0xA0, 0x180), 0x218, 0x219, 0x21A, 0x21B, 0x20AC, 0x2212, 0x2248, 0x221E]
    letters += [*range(0x2010, 0x2027), 0x202F, 0x2030, 0x2039, 0x203A, 0x2122, *range(0x2190, 0x2194), 0xD7]
    FONTS.mkdir(parents=True, exist_ok=True)
    for name, weight in WEIGHTS.items():
        font = instancer.instantiateVariableFont(TTFont(source), {"wght": weight}, updateFontNames=True)
        options = subset.Options(layout_features=["kern", "liga", "tnum", "case", "mark", "ccmp", "locl"], hinting=False)
        tool = subset.Subsetter(options)
        tool.populate(unicodes=letters)
        tool.subset(font)
        # One family of four weights, found by the same name whatever the program.
        for record in list(font["name"].names):
            if record.nameID in (1, 16):
                record.string = "Sofia Sans"
            elif record.nameID in (2, 17):
                record.string = name
            elif record.nameID == 25:
                font["name"].names.remove(record)
        font["OS/2"].usWeightClass = weight
        font.save(FONTS / f"SofiaSans-{name}.ttf")


def logo():
    from fontTools.pens.svgPathPen import SVGPathPen
    from fontTools.pens.transformPen import TransformPen
    from fontTools.ttLib import TTFont

    font = TTFont(FONTS / "SofiaSans-Bold.ttf")
    glyphs, names = font.getGlyphSet(), font.getBestCmap()
    height = 38 / font["OS/2"].sCapHeight
    pen, x = SVGPathPen(glyphs, ntos=lambda v: f"{v:.1f}".rstrip("0").rstrip(".")), 70.0
    for letter in "Rustudio":
        glyph = glyphs[names[ord(letter)]]
        glyph.draw(TransformPen(pen, (height, 0, 0, -height, x, 51)))
        x += glyph.width * height - 0.6
    for name, color in {"logo": "#1d1b19", "logo-dark": "#efebe4"}.items():
        width = math.ceil(x) + 4
        text = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} 64" width="{width}" height="64">\n  '
        text += MARK.format(color="#e8603a") + f'\n  <path fill="{color}" d="{pen.getCommands()}"/>\n</svg>\n'
        (BRAND / f"{name}.svg").write_text(text, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["icons"]:
            icons()
        case ["fonts", source]:
            fonts(source)
        case ["logo"]:
            logo()
        case _:
            sys.exit(__doc__)
