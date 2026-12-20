#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Writes core/drafting/fonts/mitcad-lines.shp, MitCad Lines (mitcad#4903).

MitCad Lines is MitCad's own single-stroke shape font, under MitCad's
licence (MIT): the font a drawing's text is drawn with when the shape font
it names is not on the computer and neither the user's font map, an
established alternative nor the default font stands in. Its letters are
drawn here on a grid (capitals 12 units high, small letters 8, descenders
4) as strokes of lines and arcs; this script writes them in the shape
description language as a Unicode font (`*UNIFONT`), which
core/drafting/src/shx/source.rs compiles. Edit the letters here and run

    python3 tools/drafting-fonts/make-lines-shp.py

A stroke is a list of points `x,y`; `@b` between two points makes that
segment an arc of bulge b (positive counterclockwise, 1 a half circle);
`|` starts another stroke. Each letter is drawn from x = 1, its advance
its width plus 2.
"""

import os
import sys

ABOVE = 12
BELOW = 4
LSB = 1
GAP = 2

# Code point: (name, width, strokes).
GLYPHS = {
    0x20: ("space", 4, ""),
    0x21: ("exclam", 0, "0,12 0,3 | 0,1 0,0"),
    0x22: ("quotedbl", 3, "0,12 0,9 | 3,12 3,9"),
    0x23: ("numbersign", 9, "2,0 3,12 | 6,0 7,12 | 0,4 8,4 | 1,8 9,8"),
    0x24: ("dollar", 8,
           "8,10 @0.4142 6,12 3,12 @1 3,6 5,6 @-1 5,0 2,0 @-0.4142 0,2 | 4,14 4,-2"),
    0x25: ("percent", 8, "0,0 8,12 | 0,10 @-1 3,10 @-1 0,10 | 5,2 @-1 8,2 @-1 5,2"),
    0x26: ("ampersand", 8, "8,0 2,9 @-1 6,9 0,3 @1 5,1 8,4"),
    0x27: ("quotesingle", 0, "0,12 0,9"),
    0x28: ("parenleft", 3, "3,13 @0.4 3,-1"),
    0x29: ("parenright", 3, "0,13 @-0.4 0,-1"),
    0x2A: ("asterisk", 6, "3,10 3,4 | 0,9 6,5 | 0,5 6,9"),
    0x2B: ("plus", 8, "4,2 4,10 | 0,6 8,6"),
    0x2C: ("comma", 1, "1,1 1,0 0,-2"),
    0x2D: ("hyphen", 6, "0,6 6,6"),
    0x2E: ("period", 0, "0,1 0,0"),
    0x2F: ("slash", 6, "0,-1 6,13"),
    0x30: ("zero", 8, "0,4 0,8 @-1 8,8 8,4 @-1 0,4"),
    0x31: ("one", 5, "0,9 3,12 3,0"),
    0x32: ("two", 8, "1,9 @-1 7,9 0,0 8,0"),
    0x33: ("three", 8, "1,12 7,12 3,7 4,7 @-1 4,0 1,0"),
    0x34: ("four", 8, "6,0 6,12 0,3 8,3"),
    0x35: ("five", 8, "7,12 1,12 0,7 4,7 @-1 4,0 1,0"),
    0x36: ("six", 8, "0,4 @-1 8,4 @-1 0,4 0,8 @-0.4142 4,12 6,12"),
    0x37: ("seven", 8, "0,12 8,12 2,0"),
    0x38: ("eight", 8, "4,6 @1 4,12 @1 4,6 @-1 4,0 @-1 4,6"),
    0x39: ("nine", 8, "8,8 @-1 0,8 @-1 8,8 8,4 @-0.4142 4,0 2,0"),
    0x3A: ("colon", 0, "0,8 0,7 | 0,1 0,0"),
    0x3B: ("semicolon", 1, "1,8 1,7 | 1,1 1,0 0,-2"),
    0x3C: ("less", 8, "8,10 0,6 8,2"),
    0x3D: ("equal", 8, "0,8 8,8 | 0,4 8,4"),
    0x3E: ("greater", 8, "0,10 8,6 0,2"),
    0x3F: ("question", 6, "0,9 @-1 6,9 3,5 3,3 | 3,1 3,0"),
    0x40: ("at", 10, "7,8 7,5 @1 10,5 10,6 @1 0,6 @0.619 8,2 | 7,6 @1 3,6 @1 7,6"),
    0x41: ("A", 8, "0,0 4,12 8,0 | 1,3 7,3"),
    0x42: ("B", 8, "0,0 0,12 4,12 @-1 4,6 0,6 | 4,6 5,6 @-1 5,0 0,0"),
    0x43: ("C", 8, "8,8 @1 0,8 0,4 @1 8,4"),
    0x44: ("D", 8, "0,0 0,12 4,12 @-0.4142 8,8 8,4 @-0.4142 4,0 0,0"),
    0x45: ("E", 8, "8,12 0,12 0,0 8,0 | 0,6 6,6"),
    0x46: ("F", 8, "8,12 0,12 0,0 | 0,6 6,6"),
    0x47: ("G", 8, "8,8 @1 0,8 0,4 @1 8,4 8,6 5,6"),
    0x48: ("H", 8, "0,0 0,12 | 8,0 8,12 | 0,6 8,6"),
    0x49: ("I", 0, "0,0 0,12"),
    0x4A: ("J", 8, "8,12 8,4 @-1 0,4"),
    0x4B: ("K", 8, "0,0 0,12 | 8,12 0,4 | 3,7 8,0"),
    0x4C: ("L", 7, "0,12 0,0 7,0"),
    0x4D: ("M", 10, "0,0 0,12 5,3 10,12 10,0"),
    0x4E: ("N", 8, "0,0 0,12 8,0 8,12"),
    0x4F: ("O", 8, "0,4 0,8 @-1 8,8 8,4 @-1 0,4"),
    0x50: ("P", 8, "0,0 0,12 5,12 @-1 5,6 0,6"),
    0x51: ("Q", 8, "0,4 0,8 @-1 8,8 8,4 @-1 0,4 | 5,2 8,-1"),
    0x52: ("R", 8, "0,0 0,12 5,12 @-1 5,6 0,6 | 5,6 8,0"),
    0x53: ("S", 8, "8,10 @0.4142 6,12 3,12 @1 3,6 5,6 @-1 5,0 2,0 @-0.4142 0,2"),
    0x54: ("T", 8, "0,12 8,12 | 4,12 4,0"),
    0x55: ("U", 8, "0,12 0,4 @1 8,4 8,12"),
    0x56: ("V", 8, "0,12 4,0 8,12"),
    0x57: ("W", 10, "0,12 2,0 5,9 8,0 10,12"),
    0x58: ("X", 8, "0,0 8,12 | 0,12 8,0"),
    0x59: ("Y", 8, "0,12 4,6 8,12 | 4,6 4,0"),
    0x5A: ("Z", 8, "0,12 8,12 0,0 8,0"),
    0x5B: ("bracketleft", 3, "3,13 0,13 0,-1 3,-1"),
    0x5C: ("backslash", 6, "0,13 6,-1"),
    0x5D: ("bracketright", 3, "0,13 3,13 3,-1 0,-1"),
    0x5E: ("asciicircum", 6, "0,9 3,12 6,9"),
    0x5F: ("underscore", 8, "0,-2 8,-2"),
    0x60: ("grave", 2, "0,12 2,10"),
    0x61: ("a", 7, "7,8 7,0 | 7,4 @1 0,4 @1 7,4"),
    0x62: ("b", 7, "0,12 0,0 | 0,4 @-1 7,4 @-1 0,4"),
    0x63: ("c", 7,
           "7,6 @0.4142 5,8 2,8 @0.4142 0,6 0,2 @0.4142 2,0 5,0 @0.4142 7,2"),
    0x64: ("d", 7, "7,12 7,0 | 7,4 @1 0,4 @1 7,4"),
    0x65: ("e", 7, "0,4 7,4 @1 0,4 0,3 @0.4142 3,0 6,0"),
    0x66: ("f", 5, "5,12 4,12 @0.4142 2,10 2,0 | 0,8 5,8"),
    0x67: ("g", 7, "7,8 7,-2 @-0.4142 5,-4 1,-4 | 7,4 @1 0,4 @1 7,4"),
    0x68: ("h", 7, "0,12 0,0 | 0,5 @-0.4142 3,8 4,8 @-0.4142 7,5 7,0"),
    0x69: ("i", 0, "0,0 0,8 | 0,10 0,11"),
    0x6A: ("j", 3, "3,8 3,-2 @-0.4142 1,-4 0,-4 | 3,10 3,11"),
    0x6B: ("k", 6, "0,12 0,0 | 6,8 0,2 | 2,4 6,0"),
    0x6C: ("l", 0, "0,12 0,0"),
    0x6D: ("m", 8, "0,8 0,0 | 0,6 @-1 4,6 4,0 | 4,6 @-1 8,6 8,0"),
    0x6E: ("n", 7, "0,8 0,0 | 0,5 @-0.4142 3,8 4,8 @-0.4142 7,5 7,0"),
    0x6F: ("o", 7, "0,4 @-1 7,4 @-1 0,4"),
    0x70: ("p", 7, "0,8 0,-4 | 0,4 @-1 7,4 @-1 0,4"),
    0x71: ("q", 7, "7,8 7,-4 | 7,4 @1 0,4 @1 7,4"),
    0x72: ("r", 5, "0,8 0,0 | 0,5 @-0.4142 3,8 5,8"),
    0x73: ("s", 6, "6,7 5,8 2,8 @1 2,4 4,4 @-1 4,0 1,0 0,1"),
    0x74: ("t", 5, "2,12 2,2 @0.4142 4,0 5,0 | 0,8 5,8"),
    0x75: ("u", 7, "0,8 0,3 @0.4142 3,0 4,0 @0.4142 7,3 | 7,8 7,0"),
    0x76: ("v", 6, "0,8 3,0 6,8"),
    0x77: ("w", 8, "0,8 2,0 4,6 6,0 8,8"),
    0x78: ("x", 6, "0,0 6,8 | 0,8 6,0"),
    0x79: ("y", 6, "0,8 3,0 | 6,8 3,0 1,-4"),
    0x7A: ("z", 6, "0,8 6,8 0,0 6,0"),
    0x7B: ("braceleft", 4,
           "4,13 @0.4142 2,11 2,7 0,6 2,5 2,1 @0.4142 4,-1"),
    0x7C: ("bar", 0, "0,13 0,-1"),
    0x7D: ("braceright", 4,
           "0,13 @-0.4142 2,11 2,7 4,6 2,5 2,1 @-0.4142 0,-1"),
    0x7E: ("asciitilde", 6, "0,6 @-1 3,6 @1 6,6"),
    0xB0: ("degree", 3, "0,10 @-1 3,10 @-1 0,10"),
    0xB1: ("plusminus", 8, "4,4 4,12 | 0,8 8,8 | 0,1 8,1"),
    0xB5: ("mu", 7, "0,-4 0,8 | 0,3 @0.4142 3,0 4,0 @0.4142 7,3 | 7,8 7,0"),
    0xD7: ("multiply", 6, "0,3 6,9 | 0,9 6,3"),
    0xD8: ("Oslash", 8, "0,4 0,8 @-1 8,8 8,4 @-1 0,4 | 0,-1 8,13"),
    0xF8: ("oslash", 7, "0,4 @-1 7,4 @-1 0,4 | 0,-1 7,9"),
    0x2205: ("emptyset", 8, "0,6 @-1 8,6 @-1 0,6 | 0,1 8,11"),
}

# Letters made of another letter and an accent: code point: (name, base,
# accent strokes in the base's frame).
DIAERESIS_CAP = "2,14 2,15 | 6,14 6,15"
DIAERESIS_SMALL = "2,10 2,11 | 5,10 5,11"
COMPOSITES = {
    0xC4: ("Adieresis", 0x41, DIAERESIS_CAP),
    0xC5: ("Aring", 0x41, "4,13 @-1 4,15 @-1 4,13"),
    0xC9: ("Eacute", 0x45, "4,14 6,16"),
    0xD6: ("Odieresis", 0x4F, DIAERESIS_CAP),
    0xDC: ("Udieresis", 0x55, DIAERESIS_CAP),
    0xE4: ("adieresis", 0x61, DIAERESIS_SMALL),
    0xE5: ("aring", 0x61, "3,9 @-1 3,11 @-1 3,9"),
    0xE9: ("eacute", 0x65, "3,10 5,12"),
    0xF6: ("odieresis", 0x6F, DIAERESIS_SMALL),
    0xFC: ("udieresis", 0x75, DIAERESIS_SMALL),
    # The diameter sign as the empty set's.
    0x2300: ("diameter", 0x2205, ""),
}


def strokes_of(spec):
    """The strokes of a spec: each a list of (x, y, bulge to the next)."""
    strokes = []
    for part in spec.split("|"):
        points = []
        bulge = 0.0
        for token in part.split():
            if token.startswith("@"):
                bulge = float(token[1:])
                if points:
                    points[-1][2] = bulge
                continue
            x, y = (float(v) for v in token.split(","))
            points.append([x, y, 0.0])
        if len(points) >= 2:
            strokes.append(points)
    return strokes


def as_int(value):
    rounded = round(value)
    if abs(rounded - value) > 1e-9:
        sys.exit(f"{value} is not on the grid")
    if not -127 <= rounded <= 127:
        sys.exit(f"{value} is too far for one move")
    return rounded


def draw(strokes, start, end):
    """The bytes drawing strokes (points with LSB added) from the pen at
    start, ending with the pen up at end."""
    out = []
    at = list(start)
    for stroke in strokes:
        x0, y0 = stroke[0][0] + LSB, stroke[0][1]
        out += [2, 8, as_int(x0 - at[0]), as_int(y0 - at[1]), 1]
        at = [x0, y0]
        for (_, _, bulge), nxt in zip(stroke, stroke[1:]):
            x, y = nxt[0] + LSB, nxt[1]
            dx, dy = as_int(x - at[0]), as_int(y - at[1])
            b = max(-127, min(127, round(bulge * 127)))
            out += [12, dx, dy, b] if b else [8, dx, dy]
            at = [x, y]
    out += [2, 8, as_int(end[0] - at[0]), as_int(end[1] - at[1]), 0]
    return out


def text_of(spec):
    """Bytes as the source writes them: moves' and arcs' operands in
    parentheses."""
    parts = []
    i = 0
    while i < len(spec):
        b = spec[i]
        if b == 8:
            parts.append(f"8,({spec[i + 1]},{spec[i + 2]})")
            i += 3
        elif b == 12:
            parts.append(f"12,({spec[i + 1]},{spec[i + 2]},{spec[i + 3]})")
            i += 4
        elif b == 7:
            parts.append(f"7,({spec[i + 1]},{spec[i + 2]})")
            i += 3
        else:
            parts.append(str(b))
            i += 1
    return ",".join(parts)


def main():
    root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    out_path = os.path.join(root, "core", "drafting", "fonts", "mitcad-lines.shp")
    advances = {}
    lines = [
        "; SPDX-License-Identifier: MIT",
        "; MitCad Lines (mitcad#4903): MitCad's own single-stroke shape font, a",
        "; Unicode font in the shape description language. Written by",
        "; tools/drafting-fonts/make-lines-shp.py: edit the letters there.",
        "*UNIFONT,6,MitCad Lines",
        f"{ABOVE},{BELOW},0,0,0,0",
        "; The line feed: one line down.",
        "*0000A,5,lf",
        "2,8,(0,-20),0",
    ]
    for code in sorted(GLYPHS):
        name, width, spec = GLYPHS[code]
        advance = width + GAP
        advances[code] = advance
        body = draw(strokes_of(spec), (0, 0), (advance, 0))
        lines.append(f"*{code:05X},{len(body)},{name}")
        lines.append(text_of(body))
    for code in sorted(COMPOSITES):
        name, base, accent = COMPOSITES[code]
        advance = advances[base]
        advances[code] = advance
        body = [7, base >> 8, base & 0xFF]
        if accent:
            # The pen is at the base's advance, up.
            body += draw(strokes_of(accent), (advance, 0), (advance, 0))
        else:
            body += [0]
        lines.append(f"*{code:05X},{len(body)},{name}")
        lines.append(text_of(body))
    with open(out_path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    print(f"{out_path}: {len(GLYPHS) + len(COMPOSITES)} shapes")


if __name__ == "__main__":
    main()
