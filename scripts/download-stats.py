#!/usr/bin/env python3
"""Counts the downloads of Rustudio and draws the chart of the README, light and dark. Started every hour by
.github/workflows/metrics.yml, on the branch « metrics » that only holds these figures.

    python scripts/download-stats.py --repo samirmedani/rustudio --dir <folder>

GitHub only knows the present total of each version: the curve comes from downloads.csv, which gets a line whenever a
figure changes, and at least one a day. A token in GITHUB_TOKEN is optional.
"""
import argparse
import csv
import datetime as dt
import json
import math
import os
import urllib.request
from xml.sax.saxutils import escape

API = "https://api.github.com"
MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
HEARTBEAT = dt.timedelta(hours=24)
# The first line of the file, as it has always been.
FIELDS = ["releve", "total", "etoiles", "versions"]
MAX_BARS = 20
FONT = "-apple-system, BlinkMacSystemFont, 'Segoe UI', 'Noto Sans', Helvetica, Arial, sans-serif"

THEMES = {
    "light": {"bg": "#fffcf7", "panel": "#efebe4", "border": "#ddd6ca", "text": "#1b1a17", "muted": "#6a645a",
              "grid": "#ddd6ca", "brand": "#cc4a24"},
    "dark": {"bg": "#1b1a17", "panel": "#26241f", "border": "#3a362f", "text": "#f6f1e8", "muted": "#a59e91",
             "grid": "#3a362f", "brand": "#f2683c"},
}


def parse(text):
    return dt.datetime.strptime(text, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=dt.timezone.utc)


def iso(moment):
    return moment.astimezone(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def get(url, token):
    request = urllib.request.Request(url, headers={
        "Accept": "application/vnd.github+json", "User-Agent": "rustudio-metrics", "X-GitHub-Api-Version": "2022-11-28"})
    if token:
        request.add_header("Authorization", "Bearer " + token)
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


def fetch(repo, token):
    """Published versions, the oldest first, with their downloads, then the stars."""
    releases, page = [], 1
    while True:
        batch = get(f"{API}/repos/{repo}/releases?per_page=100&page={page}", token)
        releases += batch
        if len(batch) < 100:
            break
        page += 1
    stars = get(f"{API}/repos/{repo}", token).get("stargazers_count", 0)
    versions = []
    for release in releases:
        if release.get("draft") or not release.get("published_at"):
            continue
        # Setup program and updates. The digests do not count.
        count = sum(asset.get("download_count", 0) for asset in release.get("assets", [])
                    if not asset.get("name", "").endswith(".sha256"))
        versions.append({"tag": release["tag_name"], "published": parse(release["published_at"]), "downloads": count})
    versions.sort(key=lambda version: version["published"])
    return versions, stars


def read_history(path):
    if not os.path.exists(path):
        return []
    rows = []
    with open(path, newline="", encoding="utf-8") as handle:
        for row in csv.DictReader(handle):
            try:
                rows.append({"time": parse(row["releve"]), "total": int(row["total"]), "stars": int(row["etoiles"]),
                             "versions": int(row["versions"])})
            except (KeyError, ValueError):
                continue
    return sorted(rows, key=lambda row: row["time"])


def write_history(path, rows):
    with open(path, "w", newline="", encoding="utf-8") as handle:
        writer = csv.writer(handle, lineterminator="\n")
        writer.writerow(FIELDS)
        for row in rows:
            writer.writerow([iso(row["time"]), row["total"], row["stars"], row["versions"]])


def record(history, now, total, stars, versions):
    """Adds a line when a figure has changed, or when the last one is a day old."""
    if history:
        last = history[-1]
        same = (last["total"], last["stars"], last["versions"]) == (total, stars, versions)
        if same and now - last["time"] < HEARTBEAT:
            return False
    history.append({"time": now, "total": total, "stars": stars, "versions": versions})
    return True


def num(value):
    return f"{value:,}"


def day_label(moment, year=False):
    label = f"{moment.day} {MONTHS[moment.month - 1]}"
    return f"{label} {moment.year}" if year else label


def ticks(maximum, count=4):
    if maximum <= 0:
        return [0, 1]
    raw = maximum / count
    magnitude = 10 ** math.floor(math.log10(raw))
    step = next(factor * magnitude for factor in (1, 2, 5, 10) if factor * magnitude >= raw)
    step = max(1, int(round(step)))
    top = step * math.ceil(maximum / step)
    return list(range(0, top + 1, step))


def text(x, y, value, size, color, weight=400, anchor="start", halo=None):
    """A halo of the background colour sets the text apart from a line that runs behind it."""
    outline = f' stroke="{halo}" stroke-width="8" stroke-linejoin="round" paint-order="stroke"' if halo else ""
    return (f'<text x="{x:.1f}" y="{y:.1f}" font-size="{size}" font-weight="{weight}" fill="{color}" '
            f'text-anchor="{anchor}"{outline}>{escape(value)}</text>')


def delta(history, total):
    """Downloads of the last seven days, or since the first line of a younger file."""
    if not history:
        return "Since the start", "+0"
    now = history[-1]["time"]
    week = [row for row in history if now - row["time"] >= dt.timedelta(days=7)]
    if week:
        return "Last 7 days", f"+{num(max(0, total - week[-1]['total']))}"
    first = history[0]
    return f"Since {day_label(first['time'])}", f"+{num(max(0, total - first['total']))}"


def render(theme, versions, history, stars):
    c = THEMES[theme]
    width, height = 960, 640
    total = sum(version["downloads"] for version in versions)
    parts = []
    add = parts.append
    latest = versions[-1] if versions else None
    summary = f"{num(total)} downloads of Rustudio, {len(versions)} versions, {stars} stars."
    add(f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" '
        f'role="img" aria-labelledby="title desc" font-family="{FONT}" style="font-variant-numeric: tabular-nums">')
    add(f'<title id="title">Downloads of Rustudio</title><desc id="desc">{escape(summary)}</desc>')
    add(f'<defs><linearGradient id="area" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{c["brand"]}" '
        f'stop-opacity="0.30"/><stop offset="1" stop-color="{c["brand"]}" stop-opacity="0"/></linearGradient></defs>')
    add(f'<rect x="0.5" y="0.5" width="{width - 1}" height="{height - 1}" rx="16" fill="{c["bg"]}" stroke="{c["border"]}"/>')

    # Total, then three figures.
    add(text(32, 58, "Downloads", 15, c["muted"], 600))
    add(text(30, 114, num(total), 54, c["text"], 700))
    add(text(32, 142, "First installations and updates, all versions together", 13, c["muted"]))
    since_label, since_value = delta(history, total)
    pills = [
        (f"Version {latest['tag'].removeprefix('v')}" if latest else "Last version", num(latest["downloads"]) if latest else "0"),
        (since_label, since_value),
        ("Stars on GitHub", f"★ {num(stars)}"),
    ]
    pill_width, gap, top = 150, 10, 36
    left = width - 32 - len(pills) * pill_width - (len(pills) - 1) * gap
    for index, (label, value) in enumerate(pills):
        x = left + index * (pill_width + gap)
        add(f'<rect x="{x}" y="{top}" width="{pill_width}" height="70" rx="12" fill="{c["panel"]}" stroke="{c["border"]}"/>')
        add(text(x + 16, top + 26, label, 12, c["muted"], 500))
        add(text(x + 16, top + 55, value, 23, c["text"], 700))

    # The total as time goes by.
    chart_left, chart_right, chart_top, chart_bottom = 72, 928, 216, 372
    add(text(32, 196, "Over time", 15, c["text"], 600))
    points = [(row["time"], row["total"]) for row in history]
    span = (points[-1][0] - points[0][0]).total_seconds() if len(points) >= 2 else 0
    scale = ticks(max([value for _, value in points] + [total]))
    top_value = scale[-1]

    def y_of(value):
        return chart_bottom - value / top_value * (chart_bottom - chart_top)

    for value in scale:
        y = y_of(value)
        dash = "" if value == 0 else ' stroke-dasharray="3 5"'
        add(f'<line x1="{chart_left}" y1="{y:.1f}" x2="{chart_right}" y2="{y:.1f}" stroke="{c["grid"]}"{dash}/>')
        add(text(chart_left - 12, y + 4, num(value), 12, c["muted"], 400, "end"))
    if span > 0:
        start = points[0][0]

        def x_of(moment):
            return chart_left + (moment - start).total_seconds() / span * (chart_right - chart_left)

        coords = [(x_of(moment), y_of(value)) for moment, value in points]
        line = " ".join(f"{'M' if i == 0 else 'L'}{x:.1f},{y:.1f}" for i, (x, y) in enumerate(coords))
        add(f'<path d="{line} L{coords[-1][0]:.1f},{chart_bottom} L{coords[0][0]:.1f},{chart_bottom} Z" fill="url(#area)"/>')
        add(f'<path d="{line}" fill="none" stroke="{c["brand"]}" stroke-width="2.5" stroke-linejoin="round" stroke-linecap="round"/>')
        last_x, last_y = coords[-1]
        add(f'<circle cx="{last_x:.1f}" cy="{last_y:.1f}" r="5" fill="{c["brand"]}" stroke="{c["bg"]}" stroke-width="2.5"/>')
        add(text(last_x - 10, last_y - 12, num(points[-1][1]), 13, c["text"], 700, "end", c["bg"]))
        labels = 5 if span >= 4 * 86_400 else 4
        for index in range(labels):
            moment = start + dt.timedelta(seconds=span * index / (labels - 1))
            anchor = "start" if index == 0 else "end" if index == labels - 1 else "middle"
            label = day_label(moment) if span >= 2 * 86_400 else f"{day_label(moment)}, {moment:%H:%M}"
            add(text(x_of(moment), chart_bottom + 22, label, 12, c["muted"], 400, anchor))
    else:
        y = y_of(total)
        add(f'<circle cx="{chart_right:.1f}" cy="{y:.1f}" r="5" fill="{c["brand"]}" stroke="{c["bg"]}" stroke-width="2.5"/>')
        add(text(chart_right - 10, y - 12, num(total), 13, c["text"], 700, "end"))
        add(text((chart_left + chart_right) / 2, (chart_top + chart_bottom) / 2,
                 "The curve grows with each count, once an hour.", 13, c["muted"], 400, "middle", c["bg"]))

    # The last versions, the newest in full colour.
    shown = versions[-MAX_BARS:]
    add(text(32, 432, "By version", 15, c["text"], 600))
    if len(versions) > len(shown):
        add(text(chart_right, 432, f"The last {len(shown)} of {len(versions)} versions", 12, c["muted"], 400, "end"))
    bars_top, bars_bottom = 470, 572
    add(f'<line x1="{chart_left}" y1="{bars_bottom}" x2="{chart_right}" y2="{bars_bottom}" stroke="{c["grid"]}"/>')
    if shown:
        slot = (chart_right - chart_left) / len(shown)
        bar = min(30.0, slot * 0.6)
        highest = max(version["downloads"] for version in shown) or 1
        for index, version in enumerate(shown):
            center = chart_left + slot * (index + 0.5)
            value = version["downloads"]
            is_latest = index == len(shown) - 1
            if value > 0:
                h = max(4.0, value / highest * (bars_bottom - bars_top))
                opacity = "1" if is_latest else "0.5"
                add(f'<rect x="{center - bar / 2:.1f}" y="{bars_bottom - h:.1f}" width="{bar:.1f}" height="{h:.1f}" '
                    f'rx="{min(4.0, bar / 4):.1f}" fill="{c["brand"]}" fill-opacity="{opacity}"/>')
                add(text(center, bars_bottom - h - 7, num(value), 12, c["text"], 600, "middle"))
            else:
                add(f'<rect x="{center - bar / 2:.1f}" y="{bars_bottom - 2:.1f}" width="{bar:.1f}" height="2" fill="{c["muted"]}" fill-opacity="0.5"/>')
                add(text(center, bars_bottom - 9, "0", 12, c["muted"], 500, "middle"))
            tag = version["tag"][1:] if version["tag"].startswith("v") else version["tag"]
            add(text(center, bars_bottom + 20, tag, 11.5, c["text"] if is_latest else c["muted"], 600 if is_latest else 400, "middle"))

    when = history[-1]["time"] if history else None
    footer = "Counted every hour by GitHub"
    if when:
        footer += f", last change on {day_label(when, year=True)} at {when:%H:%M} UTC"
    add(text(32, 620, footer, 12, c["muted"]))
    add("</svg>")
    return "\n".join(parts) + "\n"


BRANCH_README = """# Downloads of Rustudio

Written every hour by `.github/workflows/metrics.yml` of the main branch. Nothing here is to be changed by hand.

- `downloads.csv`: one line whenever a figure changes (total, stars, versions), and at least one a day.
- `downloads-light.svg`, `downloads-dark.svg`: the chart of the README.
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--repo", required=True)
    parser.add_argument("--dir", required=True)
    parser.add_argument("--now", help="time of the count (ISO, UTC), to try something")
    args = parser.parse_args()
    os.makedirs(args.dir, exist_ok=True)
    now = parse(args.now) if args.now else dt.datetime.now(dt.timezone.utc).replace(microsecond=0)
    versions, stars = fetch(args.repo, os.environ.get("GITHUB_TOKEN"))
    total = sum(version["downloads"] for version in versions)
    history_path = os.path.join(args.dir, "downloads.csv")
    history = read_history(history_path)
    added = record(history, now, total, stars, len(versions))
    write_history(history_path, history)
    for theme in THEMES:
        with open(os.path.join(args.dir, f"downloads-{theme}.svg"), "w", encoding="utf-8") as handle:
            handle.write(render(theme, versions, history, stars))
    with open(os.path.join(args.dir, "README.md"), "w", encoding="utf-8") as handle:
        handle.write(BRANCH_README)
    print(f"{num(total)} downloads, {len(versions)} versions, {stars} stars: "
          f"{'new line' if added else 'no change'} ({len(history)} lines).")


if __name__ == "__main__":
    main()
