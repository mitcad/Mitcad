#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The user guide's drawing of a wing's axes and signs (mitcad#6185).

    python3 -I tools/wing-guide-picture.py

Writes docs/images/wing/axes-and-signs.svg: one panel seen from the tip,
from above and from the front, computed as reference/solid-features.md
"Wing" defines it, with every angle positive but the twist. Run it again
after a change here; the picture is not edited by hand.
"""
import importlib.util
import math
import pathlib
import sys
from decimal import Decimal

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("airfoil", HERE / "airfoil-reference.py")
airfoil = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(airfoil)

OUT = HERE.parent / "docs" / "images" / "wing" / "axes-and-signs.svg"
SPAN, ROOT, TIP = 420.0, 300.0, 180.0
SWEEP, DIHEDRAL, INCIDENCE, TWIST = 20.0, 14.0, 8.0, -14.0
AFT = SPAN * math.tan(math.radians(SWEEP))
UP = SPAN * math.tan(math.radians(DIHEDRAL))

# Where the root's quarter chord is in each view, in the picture.
SIDE = (150.0, 250.0)  # from the tip: x right, y up
TOP = (150.0, 400.0)  # from above: x right, the span down
FRONT = (600.0, 250.0)  # from the front: the span right, y up


def outline(share):
    """The section's points in the root's plane, round from the trailing edge."""
    chord = ROOT + share * (TIP - ROOT)
    angle = math.radians(INCIDENCE + share * TWIST)
    upper, lower = [], []
    for i in range(0, 41):
        x = (1 - math.cos(math.pi * i / 40)) / 2
        s = airfoil.surfaces("2412", Decimal(repr(max(x, 1e-9))), "0.1015")
        upper.append((float(s[0]), float(s[1])))
        lower.append((float(s[2]), float(s[3])))
    points = []
    for u, v in upper[::-1] + lower[1:]:
        u, v = (u - 0.25) * chord, v * chord
        points.append((
            share * AFT + u * math.cos(angle) + v * math.sin(angle),
            share * UP - u * math.sin(angle) + v * math.cos(angle),
        ))
    return points


def on_chord(share, part):
    """The point `part` of the way along the section's chord."""
    chord = ROOT + share * (TIP - ROOT)
    angle = math.radians(INCIDENCE + share * TWIST)
    u = (part - 0.25) * chord
    return share * AFT + u * math.cos(angle), share * UP - u * math.sin(angle)


def side(p):
    return SIDE[0] + p[0], SIDE[1] - p[1]


out = []


def path(points, style, close=False):
    d = "M" + " L".join(f"{x:.1f} {y:.1f}" for x, y in points) + (" Z" if close else "")
    out.append(f'  <path d="{d}" class="{style}"/>')


def text(x, y, words, style="", anchor="middle"):
    style = f' class="{style}"' if style else ""
    out.append(f'  <text x="{x:.1f}" y="{y:.1f}" text-anchor="{anchor}"{style}>{words}</text>')


def dimension(a, b, label, at, anchor="middle"):
    path([a, b], "dim")
    text(at[0], at[1], label, "value", anchor)


def arc(center, radius, start, end):
    """An angle's arrow, from `start` to `end` degrees, y down."""
    steps = 12
    points = [
        (center[0] + radius * math.cos(math.radians(start + (end - start) * i / steps)),
         center[1] + radius * math.sin(math.radians(start + (end - start) * i / steps)))
        for i in range(steps + 1)
    ]
    path(points, "turn")


def dot(p):
    out.append(f'  <circle cx="{p[0]:.1f}" cy="{p[1]:.1f}" r="4" class="place"/>')


def side_view():
    text(SIDE[0] + 80, 40, "From the tip, along the span", "head")
    path([side(p) for p in outline(0)], "body", True)
    path([side(p) for p in outline(1)], "tip", True)
    # The placement's axes.
    path([(SIDE[0] - 100, SIDE[1]), (SIDE[0] + 290, SIDE[1])], "axis")
    text(SIDE[0] + 294, SIDE[1] + 4, "x", "axisname", "start")
    path([(SIDE[0], SIDE[1] + 60), (SIDE[0], SIDE[1] - 165)], "axis")
    text(SIDE[0], SIDE[1] - 171, "y", "axisname")
    # Incidence: the root's chord against x; twist: the tip's against it.
    ends = [side(on_chord(0, part)) for part in (-0.1, 1.05)]
    path(ends, "chord")
    arc(SIDE, 205, 0, INCIDENCE)
    text(SIDE[0] + 212, SIDE[1] + 20, "Incidence Angle", "value", "start")
    tip = side((AFT, UP))
    path([side(on_chord(1, part)) for part in (-0.1, 1.1)], "chord")
    c, s = math.cos(math.radians(INCIDENCE)), math.sin(math.radians(INCIDENCE))
    path([(tip[0] - 60 * c, tip[1] - 60 * s), (tip[0] + 150 * c, tip[1] + 150 * s)], "ghost")
    arc(tip, 140, INCIDENCE, INCIDENCE + TWIST)
    text(tip[0] + 150, tip[1] + 6, "Twist Angle", "value", "start")
    text(tip[0] + 150, tip[1] + 21, "(negative here)", "small", "start")
    text(tip[0] + 20, tip[1] - 32, "tip", "small")
    text(SIDE[0] - 70, SIDE[1] - 32, "root", "small")
    dot(SIDE)
    dot(tip)


def top_view():
    text(TOP[0] + 80, TOP[1] - 28, "From above", "head")

    def at(share, part):
        x, _ = on_chord(share, part)
        return TOP[0] + x, TOP[1] + share * SPAN

    path([at(0, 0), at(0, 1), at(1, 1), at(1, 0)], "body", True)
    quarter = [at(0, 0.25), at(1, 0.25)]
    path(quarter, "chord")
    path([quarter[0], (TOP[0], TOP[1] + SPAN + 30)], "axis")
    text(TOP[0], TOP[1] + SPAN + 46, "span", "axisname")
    arc(TOP, 190, 90, 90 - SWEEP)
    text(TOP[0] - 8, TOP[1] + 212, "Sweep Angle", "value", "end")
    a, b = at(0, 0), at(0, 1)
    dimension((a[0], a[1] + 40), (b[0], b[1] + 40), "Root Chord", ((a[0] + b[0]) / 2 + 40, a[1] + 34))
    a, b = at(1, 0), at(1, 1)
    dimension((a[0], a[1] + 20), (b[0], b[1] + 20), "Tip Chord", ((a[0] + b[0]) / 2, a[1] + 38))
    x = TOP[0] - 100
    dimension((x, TOP[1]), (x, TOP[1] + SPAN), "Span", (x - 8, TOP[1] + SPAN / 2), "end")
    text(TOP[0] + 128, TOP[1] + 268, "quarter chord", "small", "start")
    text(TOP[0] - 82, TOP[1] - 8, "leading edge", "small")
    text(TOP[0] + 235, TOP[1] - 8, "trailing edge", "small")
    dot(TOP)


def front_view():
    text(FRONT[0] + 200, 40, "From the front", "head")
    names = [outline(share) for share in (0, 1)]
    tops = [max(y for _, y in points) for points in names]
    bottoms = [min(y for _, y in points) for points in names]

    def at(share, y):
        return FRONT[0] + share * SPAN, FRONT[1] - y

    path([at(0, tops[0]), at(1, tops[1]), at(1, bottoms[1]), at(0, bottoms[0])], "body", True)
    path([at(0, 0), (FRONT[0] + SPAN + 40, FRONT[1])], "axis")
    text(FRONT[0] + SPAN + 40, FRONT[1] + 18, "span", "axisname")
    path([(FRONT[0], FRONT[1] + 60), (FRONT[0], FRONT[1] - 165)], "axis")
    text(FRONT[0], FRONT[1] - 171, "y", "axisname")
    path([at(0, 0), at(1, UP)], "chord")
    arc(FRONT, 300, 0, -DIHEDRAL)
    text(FRONT[0] + 308, FRONT[1] - 24, "Dihedral Angle", "value", "start")
    dimension(at(0, -80), at(1, -80), "Span", (FRONT[0] + SPAN / 2, FRONT[1] + 98))
    dot(FRONT)


STYLE = """
    text { font: 13px sans-serif; fill: #2b3a4a }
    .head { font-weight: bold; font-size: 15px }
    .small { font-size: 12px; fill: #5a6775 }
    .value { fill: #b45309; font-weight: bold }
    .axisname { fill: #1f5fc0; font-weight: bold }
    path { fill: none; stroke-linejoin: round }
    .body { fill: #c9ddf6; stroke: #2b3a4a; stroke-width: 1.5 }
    .tip { fill: #9cc0ec; stroke: #2b3a4a; stroke-width: 1.5 }
    .axis { stroke: #1f5fc0; stroke-width: 1.2; marker-end: url(#axis) }
    .chord { stroke: #2b3a4a; stroke-width: 1; stroke-dasharray: 9 3 2 3 }
    .ghost { stroke: #5a6775; stroke-width: 1; stroke-dasharray: 4 3 }
    .dim { stroke: #b45309; stroke-width: 1.2; marker-start: url(#value); marker-end: url(#value) }
    .turn { stroke: #b45309; stroke-width: 1.6; marker-end: url(#value) }
    .place { fill: #e07b1a; stroke: #2b3a4a; stroke-width: 1 }"""


def marker(name, color):
    return (f'    <marker id="{name}" viewBox="0 0 10 10" refX="10" refY="5" markerWidth="8" markerHeight="8" '
            f'markerUnits="userSpaceOnUse" orient="auto-start-reverse"><path d="M0 1 L10 5 L0 9 Z" fill="{color}" '
            f'style="fill: {color}"/></marker>')


def notes():
    x, y = 560.0, 460.0
    dot((x, y - 4))
    text(x + 14, y, "The quarter chord of the root lies where the wing is placed, that of the tip", "", "start")
    text(x + 14, y + 18, "where Sweep Angle and Dihedral Angle put it at this Span.", "", "start")
    lines = [
        ("Sweep Angle", "positive: the tip towards the trailing edge"),
        ("Dihedral Angle", "positive: the tip up"),
        ("Incidence Angle", "positive: the root's leading edge up"),
        ("Twist Angle", "positive: the tip's leading edge up, against the root's;"),
        ("", "negative is washout"),
        ("Span", "square to the root; negative: the other way (the other hand)"),
    ]
    y += 52
    for name, words in lines:
        if name:
            text(x + 14, y, name, "value", "start")
        text(x + 134, y, words, "", "start")
        y += 20


def main():
    side_view()
    top_view()
    front_view()
    notes()
    head = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        "<!-- SPDX-License-Identifier: MIT -->",
        "<!-- Written by tools/wing-guide-picture.py; do not edit by hand. -->",
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1100 880" width="1100" height="880" role="img" '
        'aria-labelledby="title">',
        '  <title id="title">A wing panel from the tip, from above and from the front, with its axes, sizes and '
        "angles</title>",
        "  <defs>",
        f"    <style>{STYLE}",
        "    </style>",
        marker("axis", "#1f5fc0"),
        marker("value", "#b45309"),
        "  </defs>",
        '  <rect width="1100" height="880" fill="#ffffff"/>',
    ]
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text("\n".join(head + out + ["</svg>", ""]), encoding="utf-8")


if __name__ == "__main__":
    main()
