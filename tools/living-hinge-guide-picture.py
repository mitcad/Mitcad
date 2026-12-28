#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The user guide's picture of a Living Hinge (mitcad#7214,
docs/user-guide/modify-features.md, "Living Hinge"): a plate seen from above
with the slits of one hinge across it and the panel's sizes on them.

The slits are the feature's own for these values (Slit Length 14, Slit Gap 3,
Row Pitch 3, Slit Width 0.8, Edge Slits Run Out, 13 rows over 38 mm across a
plate 43 wide): the rows lie half a period (17 / 2) from their neighbours,
every other row runs out through the plate's two edges and the rows between
keep 1.5 of the plate there.

  python3 tools/living-hinge-guide-picture.py docs/images/living-hinge/slits.svg
"""

import sys

SCALE = 11.0
PLATE = (80.0, 43.0)
AREA = (21.0, 59.0)
LENGTH, GAP, PITCH, WIDTH = 14.0, 3.0, 3.0, 0.8
ROWS = 13
LEFT, TOP = 40.0, 78.0


def rows():
    """(x, [(from, to), ...]): each row's slits, their tips along the plate's
    width; a tip past the plate's edge is a slit that runs out."""
    period = LENGTH + GAP
    keep = GAP / 2
    for k in range(-(ROWS // 2), ROWS // 2 + 1):
        x = (AREA[0] + AREA[1]) / 2 + PITCH * k
        slits = []
        for j in range(-3, 4):
            middle = PLATE[1] / 2 + period * (j + (k % 2) / 2)
            low, high = middle - LENGTH / 2, middle + LENGTH / 2
            if k % 2:
                # The rows that run out.
                if high < GAP or low > PLATE[1] - GAP:
                    continue
                low, high = max(low, -1.0), min(high, PLATE[1] + 1.0)
            else:
                low, high = max(low, keep), min(high, PLATE[1] - keep)
                if high - low < GAP:
                    continue
            slits.append((low, high))
        yield x, slits


def n(value):
    return f"{value:.1f}".rstrip("0").rstrip(".")


def main(path):
    px = lambda x: LEFT + SCALE * x  # noqa: E731
    py = lambda y: TOP + SCALE * y  # noqa: E731
    width, height = px(PLATE[0]) + LEFT, py(PLATE[1]) + 76
    out = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        "<!-- SPDX-License-Identifier: MIT -->",
        "<!-- Written by tools/living-hinge-guide-picture.py; do not edit by hand. -->",
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {n(width)} {n(height)}" width="{n(width)}" '
        f'height="{n(height)}" role="img" aria-labelledby="title">',
        '  <title id="title">A flat plate from above with rows of staggered slits across its middle, and the sizes'
        " Slit Length, Slit Gap, Row Pitch and Slit Width</title>",
        "  <defs>",
        "    <style>",
        "    text { font: 14px sans-serif; fill: #2b3a4a }",
        "    .value { fill: #b45309; font-weight: bold }",
        "    .plate { fill: #c9ddf6; stroke: #2b3a4a; stroke-width: 1.5 }",
        "    .area { fill: none; stroke: #1f5fc0; stroke-width: 1.4; stroke-dasharray: 7 4 }",
        "    .slit { fill: #ffffff; stroke: #2b3a4a; stroke-width: 1 }",
        "    .dim { fill: none; stroke: #b45309; stroke-width: 1.4; marker-start: url(#value);"
        " marker-end: url(#value) }",
        "    .out { fill: none; stroke: #b45309; stroke-width: 1 }",
        "    </style>",
        '    <marker id="value" viewBox="0 0 10 10" refX="10" refY="5" markerWidth="8" markerHeight="8"'
        ' markerUnits="userSpaceOnUse" orient="auto-start-reverse"><path d="M0 1 L10 5 L0 9 Z" fill="#b45309"/>'
        "</marker>",
        f'    <clipPath id="inside"><rect x="{n(px(0))}" y="{n(py(0))}" width="{n(SCALE * PLATE[0])}"'
        f' height="{n(SCALE * PLATE[1])}"/></clipPath>',
        "  </defs>",
        f'  <rect width="{n(width)}" height="{n(height)}" fill="#ffffff"/>',
        f'  <rect class="plate" x="{n(px(0))}" y="{n(py(0))}" width="{n(SCALE * PLATE[0])}"'
        f' height="{n(SCALE * PLATE[1])}"/>',
        '  <g clip-path="url(#inside)">',
    ]
    for x, slits in rows():
        for low, high in slits:
            out.append(f'    <rect class="slit" x="{n(px(x - WIDTH / 2))}" y="{n(py(low))}" width="{n(SCALE * WIDTH)}"'
                       f' height="{n(SCALE * (high - low))}" rx="{n(SCALE * WIDTH / 2)}"/>')
    out.append("  </g>")
    # The sketch's rectangle, a little out of the plate's edge to be seen.
    out.append(f'  <rect class="area" x="{n(px(AREA[0]))}" y="{n(py(0) - 5)}" width="{n(SCALE * (AREA[1] - AREA[0]))}"'
               f' height="{n(SCALE * PLATE[1] + 10)}"/>')
    out.append(f'  <text x="{n(px(AREA[0]))}" y="{n(py(PLATE[1]) + 28)}">Profiles: the sketched area that bends</text>')
    out.append(f'  <text x="{n(px(AREA[0]))}" y="{n(py(PLATE[1]) + 50)}">Run Out: every other row goes out through'
               " the plate's edge</text>")
    middle, half = PLATE[1] / 2, LENGTH / 2
    # Slit Length and Slit Gap beside the area, at the middle row's slits.
    x0 = (AREA[0] + AREA[1]) / 2
    side, first = AREA[0] - 5, AREA[0] + 1
    for low, high, name in ((middle - half, middle + half, "Slit Length"),
                            (middle + half, middle + half + GAP, "Slit Gap")):
        for y in (low, high):
            out.append(f'  <path class="out" d="M{n(px(side - 1))} {n(py(y))} H{n(px(first + WIDTH / 2))}"/>')
        out.append(f'  <path class="dim" d="M{n(px(side))} {n(py(low))} V{n(py(high))}"/>')
        out.append(f'  <text class="value" text-anchor="end" x="{n(px(side - 1.2))}" y="{n(py((low + high) / 2) + 5)}">'
                   f"{name}</text>")
    # Row Pitch and Slit Width above it.
    for x in (x0, x0 + PITCH):
        out.append(f'  <path class="out" d="M{n(px(x))} {n(py(2.5))} V{n(TOP - 34)}"/>')
    out.append(f'  <path class="dim" d="M{n(px(x0))} {n(TOP - 28)} H{n(px(x0 + PITCH))}"/>')
    out.append(f'  <text class="value" x="{n(px(x0 + PITCH) + 8)}" y="{n(TOP - 23)}">Row Pitch</text>')
    at, wide = AREA[1] - 1, WIDTH / 2
    y = middle
    out.append(f'  <path class="out" d="M{n(px(at + wide))} {n(py(y))} H{n(px(at + 4))}"/>')
    out.append(f'  <text class="value" x="{n(px(at + 4.5))}" y="{n(py(y) + 5)}">Slit Width</text>')
    out.append("</svg>")
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main(sys.argv[1])
