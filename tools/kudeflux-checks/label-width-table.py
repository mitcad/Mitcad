#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The tables ADVANCES, LEFT, RIGHT and KERNING of two checks of the toolbar's labels.

A check of Kudeflux reads no font. So its widths are a table, made here with
tools/light-checks/labelwidth.py from the fonts that fontconfig names
(calibrated with Noto Sans and Noto Sans CJK): each character's advance and
the interface font's pair kerning, in Qt's 1/64 px at the labels' size. A
text measured with the table has the width that labelwidth.py gives it.

  python3 -I tools/kudeflux-checks/label-width-table.py
  python3 -I tools/kudeflux-checks/label-width-table.py --english

prints the four tables: of every language for translated-label-widths/main.js,
with --english those of the letters and signs of English labels for
ribbon-names/main.js. They go there when the labels' font or size changes.
"""

import collections
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "light-checks"))

import labelwidth  # noqa: E402

# Latin, Greek, Cyrillic, Vietnamese, punctuation, currency, letterlike,
# arrows and mathematics; those of the fallback fonts after them.
KERNED = [(0x20, 0x24F), (0x2B0, 0x2FF), (0x370, 0x52F), (0x1E00, 0x1EFF), (0x2000, 0x206F), (0x20A0, 0x20BF),
          (0x2100, 0x214F), (0x2190, 0x22FF)]
# The letters and signs of an English label.
ENGLISH = [(0x20, 0x17F), (0x2010, 0x203A), (0x2122, 0x2122), (0x2190, 0x2193), (0x2212, 0x2212)]
OTHERS = [(0x2460, 0x24FF), (0x25A0, 0x25FF), (0x3000, 0x30FF), (0x4E00, 0x9FFF), (0xAC00, 0xD7A3), (0xFF00, 0xFFEF)]


def spans(codes):
    """Code points in rising order as "20-22 41"."""
    out = []
    for code in codes:
        if out and out[-1][1] == code - 1:
            out[-1][1] = code
        else:
            out.append([code, code])
    return " ".join(f"{a:x}" if a == b else f"{a:x}-{b:x}" for a, b in out)


def table(name, rows):
    """A JavaScript constant: the rows, joined by "|", in lines of 116."""
    text = "|".join(rows)
    lines = [text[i:i + 112] for i in range(0, len(text), 112)]
    print(f"const {name} =\n" + " +\n".join(f'  "{line}"' for line in lines) + ";")


def main():
    kerned, others = (ENGLISH, []) if sys.argv[1:] == ["--english"] else (KERNED, OTHERS)
    measure = labelwidth.Measure()
    font = measure.fonts[0]
    advances = collections.defaultdict(list)
    for first, last in kerned + others:
        for code in range(first, last + 1):
            advances[measure.fixed(chr(code))].append(code)
    table("ADVANCES", [f"{width}:{spans(codes)}" for width, codes in sorted(advances.items())])

    codes = [code for first, last in kerned for code in range(first, last + 1) if code in font.cmap]
    scale = measure.pixels / font.units * 64
    rows = collections.defaultdict(list)
    for left in codes:
        row = tuple(round(font.kern(font.cmap[left], font.cmap[right]) * scale) for right in codes)
        if any(row):
            rows[row].append(left)
    columns = collections.defaultdict(list)
    for at, right in enumerate(codes):
        column = tuple(row[at] for row in rows)
        if any(column):
            columns[column].append(right)
    table("LEFT", [spans(same) for same in rows.values()])
    table("RIGHT", [spans(same) for same in columns.values()])
    table("KERNING", [" ".join(f"{at}:{column[row]}" for at, column in enumerate(columns) if column[row])
                      for row in range(len(rows))])


if __name__ == "__main__":
    main()
