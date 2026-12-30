#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The user guide's drawing of a propeller (mitcad#7254).

    python3 -I tools/propeller-guide-picture.py

Writes docs/images/propeller/stations-and-rotation.svg: the example of
reference/solid-features.md "Propeller" from behind and from the side, with
its round root, broad middle and narrow tip, and its sections at their blade
angles, computed by tools/propeller-reference.py. Run it again after a
change here; the picture is not edited by hand.
"""
import importlib.util
import math
import pathlib
import sys

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("reference", HERE / "propeller-reference.py")
reference = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(reference)
reference.POINTS, reference.PLACES = 60, 60

OUT = HERE.parent / "docs" / "images" / "propeller" / "stations-and-rotation.svg"
HUB, LENGTH, BORE, OUTER = 20.0, 32.0, 4.0, 150.0
SCALE = 1.7
BEHIND = (285.0, 330.0)  # the shaft's axis in the view from behind
SIDE = (680.0, 330.0)  # the middle of the hub in the view from the side
NAMES = {22: "1", 30: "2", 42: "3", 75: "4", 135: "5"}

out = []


def path(points, style, close=False):
    d = "M" + " L".join(f"{x:.1f} {y:.1f}" for x, y in points) + (" Z" if close else "")
    out.append(f'  <path d="{d}" class="{style}"/>')


def text(x, y, words, style="", anchor="middle"):
    style = f' class="{style}"' if style else ""
    out.append(f'  <text x="{x:.1f}" y="{y:.1f}" text-anchor="{anchor}"{style}>{words}</text>')


def circle(center, radius, style):
    out.append(f'  <circle cx="{center[0]:.1f}" cy="{center[1]:.1f}" r="{radius:.1f}" class="{style}"/>')


def arc(center, radius, start, end, style="turn"):
    """An arrow round, from `start` to `end` degrees, y down."""
    path([(center[0] + radius * math.cos(math.radians(start + (end - start) * i / 24)),
           center[1] + radius * math.sin(math.radians(start + (end - start) * i / 24)))
          for i in range(25)], style)


def radii(blade):
    """The places along the blade from inside the hub to its end."""
    places = [15 + (blade.start - 15) * i / 80 for i in range(81)]
    return places + [blade.start + blade.length * math.sin(0.5 * math.pi * i / 24) for i in range(1, 25)]


def from_behind(blade):
    """Looking the way it pulls: a clockwise propeller turns clockwise here.
    x is to the right and y down, the way the first blade moves."""
    text(BEHIND[0], 40, "From behind, looking the way it pulls", "head")
    circle(BEHIND, OUTER * SCALE, "ghost")
    front = []
    back = []
    for r in radii(blade):
        across = [-x for x, _ in blade.section(r)]
        front.append((r, max(across)))
        back.append((r, min(across)))
    for turn in (240, 120, 0):
        c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))

        def at(p, c=c, s=s):
            return (BEHIND[0] + SCALE * (p[0] * c - p[1] * s), BEHIND[1] + SCALE * (p[0] * s + p[1] * c))

        path([at(p) for p in front + back[::-1]], "body" if turn else "first", True)
        if not turn:
            path([at(p) for p in front if p[0] > HUB], "edge")
    circle(BEHIND, HUB * SCALE, "hub")
    circle(BEHIND, BORE * SCALE, "hole")
    for r, name in NAMES.items():
        x = BEHIND[0] + SCALE * r
        half = 0.5 * blade.chord(r) * SCALE + 7
        path([(x, BEHIND[1] - half), (x, BEHIND[1] + half)], "station")
        text(x, BEHIND[1] - half - 5, name, "value")
    arc(BEHIND, 222, 12, 52)
    text(BEHIND[0] + 62, BEHIND[1] + 150, "Rotation", "value", "start")
    text(BEHIND[0] + 62, BEHIND[1] + 166, "Clockwise", "small", "start")
    text(BEHIND[0] + 95, BEHIND[1] + 58, "leading edge", "small", "start")
    text(BEHIND[0], BEHIND[1] + OUTER * SCALE + 22, "Diameter: the circle the tips sweep", "small")


def from_the_side(blade):
    """The first blade up, the way it pulls to the left."""
    text(SIDE[0], 40, "From the side", "head")
    ahead, behind = [], []
    for r in radii(blade):
        along = [y for _, y in blade.section(r)]
        ahead.append((SIDE[0] - SCALE * max(along), SIDE[1] - SCALE * r))
        behind.append((SIDE[0] - SCALE * min(along), SIDE[1] - SCALE * r))
    path(ahead + behind[::-1], "first", True)
    half, round_ = 0.5 * LENGTH * SCALE, HUB * SCALE
    path([(SIDE[0] - half, SIDE[1] - round_), (SIDE[0] + half, SIDE[1] - round_),
          (SIDE[0] + half, SIDE[1] + round_), (SIDE[0] - half, SIDE[1] + round_)], "hub", True)
    path([(SIDE[0] + 80, SIDE[1]), (SIDE[0] - 105, SIDE[1])], "axis")
    text(SIDE[0] - 108, SIDE[1] - 8, "Pulls", "axisname")
    path([(SIDE[0], SIDE[1] - OUTER * SCALE - 12), (SIDE[0], SIDE[1] + 70)], "ghost")
    text(SIDE[0], SIDE[1] + 86, "plane of rotation", "small")
    y = SIDE[1] + round_ + 68
    path([(SIDE[0] - half, y), (SIDE[0] + half, y)], "dim")
    text(SIDE[0], y + 18, "Hub Length", "value")
    x = SIDE[0] + 100
    path([(x, SIDE[1] - round_), (x, SIDE[1] + round_)], "dim")
    text(x + 8, SIDE[1] + 4, "Hub Diameter", "value", "start")
    x = SIDE[0] + 60
    top = SIDE[1] - SCALE * OUTER
    start = SIDE[1] - SCALE * blade.start
    path([(x, top), (x, start)], "dim")
    text(x + 8, 0.5 * (top + start) + 4, "Tip length", "value", "start")


def sections(blade):
    """The sections out along the blade, each in the same way round."""
    text(1010, 40, "Sections, from the tip", "head")
    names = [(135, "5  Airfoil, narrow near the tip"), (75, "4  Airfoil, the longest chord"),
             (42, "3  Ellipse"), (22, "1, 2  Circle, the round shank")]
    y = 118.0
    for r, name in names:
        center = (1010.0, y)
        points = [(center[0] + 3 * a, center[1] - 3 * b) for a, b in blade.section(r)]
        path([(center[0] - 95, y), (center[0] + 110, y)], "ghost")
        path(points, "first", True)
        if r != 22:
            c, s = math.cos(blade.angle(r)), math.sin(blade.angle(r))
            size = 3 * blade.chord(r) + 20
            path([(center[0] - 0.4 * size * c, y - 0.4 * size * s),
                  (center[0] + 0.85 * size * c, y + 0.85 * size * s)], "chord")
            arc(center, 88, 0, math.degrees(blade.angle(r)))
            text(center[0] + 96, y + 22, f"{math.degrees(blade.angle(r)):.0f}°", "value", "start")
        text(center[0] - 95, y - 40, name, "small", "start")
        y += 125
    y = 575
    path([(1010, y), (920, y)], "turn")
    text(965, y + 18, "Rotation", "value")
    path([(1010, y), (1010, y - 45)], "axis")
    text(1016, y - 34, "Pulls", "axisname", "start")
    text(1022, y + 4, "Blade Angle is from the plane", "", "start")
    text(1022, y + 20, "of rotation to the chord.", "", "start")


STYLE = """
    text { font: 13px sans-serif; fill: #2b3a4a }
    .head { font-weight: bold; font-size: 15px }
    .small { font-size: 12px; fill: #5a6775 }
    .value { fill: #b45309; font-weight: bold }
    .axisname { fill: #1f5fc0; font-weight: bold }
    path, circle { fill: none; stroke-linejoin: round }
    .body { fill: #c9ddf6; stroke: #2b3a4a; stroke-width: 1.2 }
    .first { fill: #9cc0ec; stroke: #2b3a4a; stroke-width: 1.5 }
    .hub { fill: #e3e9f0; stroke: #2b3a4a; stroke-width: 1.5 }
    .hole { fill: #ffffff; stroke: #2b3a4a; stroke-width: 1.2 }
    .edge { stroke: #1f5fc0; stroke-width: 2.6 }
    .station { stroke: #b45309; stroke-width: 1.2; stroke-dasharray: 5 3 }
    .axis { stroke: #1f5fc0; stroke-width: 1.6; marker-end: url(#axis) }
    .chord { stroke: #2b3a4a; stroke-width: 1; stroke-dasharray: 9 3 2 3 }
    .ghost { stroke: #5a6775; stroke-width: 1; stroke-dasharray: 4 3 }
    .dim { stroke: #b45309; stroke-width: 1.2; marker-start: url(#value); marker-end: url(#value) }
    .turn { stroke: #b45309; stroke-width: 1.8; marker-end: url(#value) }"""


def marker(name, color):
    return (f'    <marker id="{name}" viewBox="0 0 10 10" refX="10" refY="5" markerWidth="8" markerHeight="8" '
            f'markerUnits="userSpaceOnUse" orient="auto-start-reverse"><path d="M0 1 L10 5 L0 9 Z" fill="{color}" '
            f'style="fill: {color}"/></marker>')


def main():
    blade = reference.example()
    from_behind(blade)
    from_the_side(blade)
    sections(blade)
    head = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        "<!-- SPDX-License-Identifier: MIT -->",
        "<!-- Written by tools/propeller-guide-picture.py; do not edit by hand. -->",
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1230 640" width="1230" height="640" role="img" '
        'aria-labelledby="title">',
        '  <title id="title">A propeller from behind and from the side, with its round root, broad middle and '
        "narrow tip, and its sections at their blade angles</title>",
        "  <defs>",
        f"    <style>{STYLE}",
        "    </style>",
        marker("axis", "#1f5fc0"),
        marker("value", "#b45309"),
        "  </defs>",
        '  <rect width="1230" height="640" fill="#ffffff"/>',
    ]
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text("\n".join(head + out + ["</svg>", ""]), encoding="utf-8")


if __name__ == "__main__":
    main()
