"""Render the support grid from site/support.json into the site and the README.

One data file, three readers: the web page gets HTML tables; README.md
gets one SVG picture per grid, which shrinks to fit a phone screen
(GitHub scrolls a wide Markdown table sideways and its styles cannot be
changed), with the linked Markdown table folded under it. With --check it only
reports drift, so CI fails when someone edits one copy by hand. 
Usage: support_matrix.py [--check]
"""
import html
import json
import sys
from pathlib import Path

import functionality_checklist

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "site/support.json"
ISSUES = "https://github.com/openrattleorg/rattle/issues/"
START, END = "<!-- support:start -->", "<!-- support:end -->"
TARGETS = {"site/index.html": "html", "README.md": "md"}
FILL = {"yes": "#d3efd6", "dev": "#fbefc0", "plan": "#ead9c6", "research": "#e6dcf3"}
FONT = "-apple-system, BlinkMacSystemFont, 'Segoe UI', Helvetica, Arial, sans-serif"
HEAD_W, COL_W, LINE, PAD = 230, 128, 17, 9


def done_of(rows):
    """How many of the checklist rows are not open: Yes, or an owner ruling."""
    return sum(r.get("openrattle") != "No" for r in rows)


def progress(row, cell, rows):
    """The "N of M" a cell shows, from what its fourth element names.

    {"areas": [...]}: every checklist row of those areas; they count as done
    only where the cell's platform runs them (status yes), since a feature
    works on a platform only once Rattle does. {"rows": [ids]}: those
    checklist rows. {"checks": [...]}: the CI checks run there, out of the
    grid row's "checks".
    """
    status, _, _, src = cell
    if "checks" in src:
        unknown = set(src["checks"]) - set(row["checks"])
        if unknown:
            raise ValueError(f"{row['capability']}: checks {sorted(unknown)} not in the row's list")
        return f"{len(src['checks'])} of {len(row['checks'])} checks"
    if "areas" in src:
        picked = [r for r in rows if r.get("area") in src["areas"]]
        done = done_of(picked) if status == "yes" else 0
    else:
        by_id = {r["id"]: r for r in rows}
        missing = [i for i in src["rows"] if i not in by_id]
        if missing:
            raise ValueError(f"{row['capability']}: no checklist rows {missing}")
        picked = [by_id[i] for i in src["rows"]]
        done = done_of(picked)
    if not picked:
        raise ValueError(f"{row['capability']}: no checklist rows for {src}")
    return f"{done} of {len(picked)} features"


def from_checklist(data, rows):
    """`data` with every cell's progress counted from the checklist `rows`.

    A ["checklist", AREA, issue] cell takes its status from its area too.
    Every cell ends up [status, note, issue, progress].
    """
    grids = []
    for grid in data["grids"]:
        out_rows = []
        for row in grid["rows"]:
            cells = []
            for cell in row["cells"]:
                status, note, issue = cell[:3]
                if status == "checklist":
                    area = [r for r in rows if r.get("area") == note]
                    if not area:
                        raise ValueError(f"{grid['id']}: no checklist rows in area {note!r}")
                    done = done_of(area)
                    status = "yes" if done == len(area) else "dev" if done else "plan"
                    cells.append([status, "", issue, f"{done} of {len(area)} features"])
                elif len(cell) == 4:
                    cells.append([status, note, issue, progress(row, cell, rows)])
                else:
                    raise ValueError(f"{grid['id']}: '{row['capability']}' has a cell with no progress source")
            out_rows.append({**row, "cells": cells})
        grids.append({**grid, "rows": out_rows})
    return {**data, "grids": grids}


def svg_path(grid):
    return f"site/support-{grid['id']}.svg"


def wrap(text, width):
    """Greedy word wrap by character count; SVG text has no wrapping of its own."""
    lines, line = [], ""
    for word in text.split():
        if line and len(line) + 1 + len(word) > width:
            lines.append(line)
            line = word
        else:
            line = f"{line} {word}".strip()
    return lines + [line] if line else lines


def render_svg(legend, grid):
    """One grid as a standalone SVG, sized by its content and scaled by the reader."""
    cols = grid["columns"]
    width = HEAD_W + COL_W * len(cols)
    out, y = [], 0

    def text_lines(x, top, lines, weight=400):
        for i, line in enumerate(lines):
            out.append(f'<text x="{x}" y="{top + PAD + 13 + i * LINE}" font-weight="{weight}">{html.escape(line)}</text>')

    heads = [wrap(c, 15) for c in cols]
    head_h = max(map(len, heads)) * LINE + 2 * PAD
    for i, lines in enumerate(heads):
        text_lines(HEAD_W + i * COL_W + PAD, head_h - 2 * PAD - len(lines) * LINE + PAD, lines, 700)
    y = head_h
    out.append(f'<rect x="0" y="{y - 2}" width="{width}" height="2" fill="#000"/>')
    for row in grid["rows"]:
        cells = [[legend[c[0]][1]] + wrap(cell_words(c), 15) for c in row["cells"]]
        name = wrap(row["capability"], 28)
        h = max(len(name), *map(len, cells)) * LINE + 2 * PAD
        text_lines(PAD, y, name, 700)
        for i, ((status, *_), lines) in enumerate(zip(row["cells"], cells)):
            x = HEAD_W + i * COL_W
            out.append(f'<rect x="{x + 1}" y="{y + 1}" width="{COL_W - 2}" height="{h - 2}" fill="{FILL[status]}"/>')
            text_lines(x + PAD, y, lines[:1], 700)
            text_lines(x + PAD, y + LINE, lines[1:])
        y += h
    title = html.escape(grid["title"])
    return "\n".join([
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {y}" width="{width}" height="{y}" role="img" aria-label="{title}">',
        f"<title>{title}</title>",
        f'<rect width="{width}" height="{y}" fill="#fff"/>',
        f'<g font-family="{FONT}" font-size="14" fill="#1a1a1a">',
        *out, "</g>", "</svg>", ""])


def cell_words(cell):
    """The progress, then the note: "3 of 8 features, machine code"."""
    _, note, _, count = cell
    return f"{count}, {note}" if note else count


def cell_text(legend, cell, fmt):
    status, _, issue, _ = cell
    text = f"{legend[status][0]} {cell_words(cell)}"
    if fmt == "html":
        text = html.escape(text)
        return f'<a href="{ISSUES}{issue}">{text}</a>' if issue else text
    return f"[{text}]({ISSUES}{issue})" if issue else text


def legend_line(legend, fmt):
    parts = [f"{icon} {words}" for icon, words in legend.values()]
    text = " · ".join(parts)
    return f'<p class="legend">{html.escape(text)}</p>' if fmt == "html" else text


def render(data, fmt):
    legend = data["legend"]
    out = [START]
    if fmt == "md":
        out.append("")
    out.append(legend_line(legend, fmt))
    for grid in data["grids"]:
        width = len(grid["columns"])
        for row in grid["rows"]:
            if len(row["cells"]) != width:
                raise ValueError(f"{grid['id']}: '{row['capability']}' has {len(row['cells'])} cells, not {width}")
            for status, *_ in row["cells"]:
                if status not in legend:
                    raise ValueError(f"{grid['id']}: unknown status {status!r}")
        if fmt == "html":
            out.append(f"<h3>{html.escape(grid['title'])}</h3>")
            out.append('<div class="scroll"><table class="support">')
            heads = "".join(f"<th>{html.escape(c)}</th>" for c in grid["columns"])
            out.append(f"<thead><tr><th></th>{heads}</tr></thead><tbody>")
            for row in grid["rows"]:
                cells = "".join(
                    f'<td class="s-{c[0]}" data-label="{html.escape(col)}">{cell_text(legend, c, fmt)}</td>'
                    for col, c in zip(grid["columns"], row["cells"]))
                out.append(f"<tr><th>{html.escape(row['capability'])}</th>{cells}</tr>")
            out.append("</tbody></table></div>")
        else:
            # Nothing folded, and nothing to scroll sideways: a wide markdown
            # table scrolls on GitHub, the image fits the page and zooms.
            # The tracking issues are linked from the same grid on the site.
            alt = html.escape(grid["title"])
            out += ["", f"**{grid['title']}**", "",
                    f'<a href="{svg_path(grid)}"><img src="{svg_path(grid)}" alt="{alt}" width="100%"></a>']
    if fmt == "md":
        out.append("")
    out.append(END)
    return "\n".join(out)


def splice(text, block):
    a, b = text.index(START), text.index(END) + len(END)
    return text[:a] + block + text[b:]


def main(argv):
    check = "--check" in argv
    data = json.loads(DATA.read_text(encoding="utf-8"))
    checklist = (ROOT / functionality_checklist.NAME).read_text(encoding="utf-8")
    data = from_checklist(data, functionality_checklist.parse(checklist)[1])
    stale = []
    wanted = {rel: (lambda rel=rel, fmt=fmt: splice((ROOT / rel).read_text(encoding="utf-8"), render(data, fmt)))
              for rel, fmt in TARGETS.items()}
    for grid in data["grids"]:
        wanted[svg_path(grid)] = lambda grid=grid: render_svg(data["legend"], grid)
    for rel, make in wanted.items():
        path = ROOT / rel
        old = path.read_text(encoding="utf-8") if path.exists() else None
        new = make()
        if new != old:
            stale.append(rel)
            if not check:
                path.write_text(new, encoding="utf-8")
    if check:
        for rel in stale:
            print(f"::error file={rel}::support grid differs from site/support.json; run .github/scripts/support_matrix.py")
        return 1 if stale else 0
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
