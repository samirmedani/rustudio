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
RUST, CREAM = "#e8603a", "#f7f2ea"
# Same drawing as `rustudio_core::look::mark`, on a square of 64: for each row, the sides of its segments.
ROWS = [[(12, 44)], [(12, 25.8), (33.5, 50.6)], [(12, 46.2)], [(12, 25.8), (30.2, 45.1)], [(12, 25.8), (36.2, 52.8)]]
LEFT, TOP, WIDTH, HEIGHT, THICKNESS, STEP, RADIUS = 12, 9, 40.8, 46, 7.4, 9.65, 1.4


def number(value):
    return f"{value:.3f}".rstrip("0").rstrip(".")


def segments(color, left, top, scale, thickness, step, radius, snap=lambda v: v):
    """The mark, whose drawing starts at this corner."""
    lines = []
    for i, row in enumerate(ROWS):
        for start, end in row:
            a, b = snap((start - LEFT) * scale), snap((end - LEFT) * scale)
            place = [left + a, top + i * step, b - a, thickness, radius]
            lines.append('<rect x="%s" y="%s" width="%s" height="%s" rx="%s"/>' % tuple(map(number, place)))
    return f'<g fill="{color}">\n    ' + "\n    ".join(lines) + "\n  </g>"


def mark(color):
    return segments(color, LEFT, TOP, 1, THICKNESS, STEP, RADIUS)


def tile(size=None):
    """The app icon, on a square of 256: the mark on a tile of rust. Small sizes keep to whole pixels."""
    if size:
        pixel = 256 / size
        thickness = {16: 2, 20: 2, 24: 2, 32: 3, 40: 4, 48: 5}[size]
        height = 5 * thickness + 4
        scale = height / HEIGHT
        left, top = round((size - WIDTH * scale) / 2), (size - height) // 2
        radius = min(0.4, RADIUS * scale)
        drawing = segments(CREAM, left, top, scale, thickness, thickness + 1, radius, round)
        drawing = f'<g transform="scale({number(pixel)})">{drawing}</g>'
        side, corner = 256, 56
    else:
        scale = 3.1
        left, top = (256 - WIDTH * scale) / 2, (256 - HEIGHT * scale) / 2
        drawing = segments(CREAM, left, top, scale, THICKNESS * scale, STEP * scale, RADIUS * scale)
        side, corner = 240, 54
    edge = (256 - side) / 2
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256">
  <rect x="{number(edge)}" y="{number(edge)}" rx="{corner}" height="{side}" width="{side}" fill="{RUST}"/>
  {drawing}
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
    large = tile()
    BRAND.mkdir(parents=True, exist_ok=True)
    (BRAND / "icon.svg").write_text(large, encoding="utf-8", newline="\n")
    (BRAND / "icon-small.svg").write_text(tile(32), encoding="utf-8", newline="\n")
    head = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" color="{RUST}">\n  '
    (BRAND / "mark.svg").write_text(head + mark("currentColor") + "\n</svg>\n", encoding="utf-8", newline="\n")
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        sizes = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
        images = [picture(tile(size) if size <= 48 else large, size, folder) for size in sizes]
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
        text += mark(RUST) + f'\n  <path fill="{color}" d="{pen.getCommands()}"/>\n</svg>\n'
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
