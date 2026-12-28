#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The user guide's drawings of a wing of several sections and of its ribs
and spars (mitcad#7196).

    python3 -I tools/wing-structure-guide-pictures.py

Writes into docs/images/wing/, all computed as docs/wings.md defines it:

- sections-and-measures.svg: the guide's wing of three panels from above and
  from the front, with what each value is measured along;
- chord-and-alignment.svg: one panel with a linear and with an elliptical
  chord, and an elliptical wingtip that ends on two lines of its panel;
- ribs-and-spars.svg: the guide's half wing with eleven ribs from above, and
  its fourth rib with the openings of both spars;
- skin-allowance.svg: the allowance square to a leaning surface, and what a
  rib has of it in its own plane.

Run it again after a change here; the pictures are not edited by hand. Needs
Python 3 alone.
"""
import importlib.util
import math
import pathlib
import sys
from decimal import Decimal

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("guide", HERE / "wing-guide-picture.py")
guide = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(guide)
path, text, dimension, arc = guide.path, guide.text, guide.dimension, guide.arc

FOLDER = HERE.parent / "docs" / "images" / "wing"
STYLE = guide.STYLE + """
    .rib { fill: #e8c98f; stroke: #8a6420; stroke-width: 0.8 }
    .ply { fill: #b98645; stroke: #5f4214; stroke-width: 0.8 }
    .tube { fill: #5a6775; stroke: #2b3a4a; stroke-width: 0.6 }
    .bar { fill: #d9a75c; stroke: #7a5a1e; stroke-width: 0.6 }
    .hole { fill: #ffffff; stroke: #8a6420; stroke-width: 1 }
    .outer { fill: #eef4fc; stroke: #2b3a4a; stroke-width: 1.2 }
    .skin { fill: #c9ddf6; stroke: #2b3a4a; stroke-width: 1.2 }"""


def section(code):
    """The points of a chord of 1, `(x, upper, lower)`, round from the nose."""
    points = []
    for i in range(61):
        x = (1 - math.cos(math.pi * i / 60)) / 2
        s = guide.airfoil.surfaces(code, Decimal(repr(max(x, 1e-9))), "0.1015")
        points.append([float(value) for value in s])
    return [(p[0], p[1]) for p in points], [(p[2], p[3]) for p in points]


def height(side, x):
    """A surface's height at a share of the chord."""
    for a, b in zip(side, side[1:]):
        if a[0] <= x <= b[0]:
            return a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0])
    return side[-1][1]


def write(name, title, width, tall):
    head = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        "<!-- SPDX-License-Identifier: MIT -->",
        "<!-- Written by tools/wing-structure-guide-pictures.py; do not edit by hand. -->",
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {tall}" width="{width}" '
        f'height="{tall}" role="img" aria-labelledby="title">',
        f'  <title id="title">{title}</title>',
        "  <defs>",
        f"    <style>{STYLE}",
        "    </style>",
        guide.marker("axis", "#1f5fc0"),
        guide.marker("value", "#b45309"),
        "  </defs>",
        f'  <rect width="{width}" height="{tall}" fill="#ffffff"/>',
    ]
    FOLDER.mkdir(parents=True, exist_ok=True)
    (FOLDER / name).write_text("\n".join([*head, *guide.out, "</svg>", ""]), encoding="utf-8")
    guide.out.clear()


# ---- A wing of three panels ----

# Name, chord, code, incidence of the stations; span, sweep, dihedral of the
# panels between them.
STATIONS = [("Root", 300, "2415", 2), ("Station 1", 260, "2412", 2),
            ("Station 2", 200, "2410", 0), ("Tip", 150, "0010", -2)]
PANELS = [(400, 0, 2), (350, 10, 5), (250, 25, 12)]
EXTENSION = 20.0


def places():
    """The stations' quarter chords: along the span, aft and up."""
    found = [(0.0, 0.0, 0.0)]
    for span, sweep, dihedral in PANELS:
        z, x, y = found[-1]
        found.append((z + span, x + span * math.tan(math.radians(sweep)),
                      y + span * math.tan(math.radians(dihedral))))
    return found


def three_panels():
    scale, left, top, front = 0.86, 110.0, 150.0, 640.0
    stations = places()

    def above(z, x):
        return left + z * scale, top + x * scale

    def ahead(z, y):
        return left + z * scale, front - y * scale

    text(left, 30, "From above", "head", "start")
    edges = [(place, chord) for place, (_, chord, _, _) in zip(stations, STATIONS)]
    for i, (inner, outer) in enumerate(zip(edges, edges[1:])):
        (a, c), (b, d) = inner, outer
        path([above(a[0], a[1] - c / 4), above(b[0], b[1] - d / 4),
              above(b[0], b[1] + 0.75 * d), above(a[0], a[1] + 0.75 * c)],
             "tip" if i % 2 else "body", True)
    # The rounded tip: as deep as the section is thick at every point.
    (z, x, y), chord = edges[-1]
    upper, lower = section(STATIONS[-1][2])
    thick = [(u[0], u[1] - low[1]) for u, low in zip(upper, lower)]
    most = max(t for _, t in thick)
    path([above(z + EXTENSION * t / most, x + (u - 0.25) * chord) for u, t in thick], "outer", True)
    path([above(place[0], place[1]) for place in stations], "chord")
    for i, ((z, x, _), (name, chord, code, incidence)) in enumerate(zip(stations, STATIONS)):
        guide.dot(above(z, x))
        side = above(z, x - chord / 4)
        # The tip's beside it, the others' over their leading edge.
        words = (side[0], side[1] - 28) if i < 3 else (side[0] + 26, side[1] + 50)
        text(*words, name, "head", "start")
        turn = f"{incidence}°".replace("-", "−")
        text(words[0], words[1] + 17, f"NACA {code}, {turn}", "small", "start")
        end = above(z, x + 0.75 * chord)
        dimension((side[0] - 9, side[1]), (side[0] - 9, end[1]), f"{chord} mm",
                  (side[0] - 14, (side[1] + end[1]) / 2 + 40), "end")
    for i, (span, sweep, _) in enumerate(PANELS):
        a, b = stations[i], stations[i + 1]
        at = above(a[0], 0)[0], above(0, 330)[1]
        to = above(b[0], 0)[0], at[1]
        dimension(at, to, f"Span {span} mm", ((at[0] + to[0]) / 2, at[1] + 18))
        if sweep:
            start = above(a[0], a[1])
            path([start, (start[0] + 175, start[1])], "ghost")
            arc(start, 150, 0, sweep)
            text(start[0] + 135 - sweep, start[1] + 50 + 2 * sweep, f"Sweep Angle {sweep}°", "value", "end" if sweep > 20 else "start")

    text(left, 490, "From the front", "head", "start")
    sides = [section(code) for _, _, code, _ in STATIONS]
    tops = [max(v for _, v in one[0]) * chord for one, (_, chord, _, _) in zip(sides, STATIONS)]
    lows = [min(v for _, v in one[1]) * chord for one, (_, chord, _, _) in zip(sides, STATIONS)]
    for i in range(3):
        a, b = stations[i], stations[i + 1]
        path([ahead(a[0], a[2] + tops[i]), ahead(b[0], b[2] + tops[i + 1]),
              ahead(b[0], b[2] + lows[i + 1]), ahead(a[0], a[2] + lows[i])],
             "tip" if i % 2 else "body", True)
        start = ahead(a[0], a[2])
        path([start, (start[0] + 190, start[1])], "ghost")
        angle = PANELS[i][2]
        arc(start, 180, 0, -angle)
        text(start[0] + 130, start[1] + 30, f"Dihedral Angle {angle}°", "value", "middle")
    z, _, y = stations[-1]
    middle, half = (tops[-1] + lows[-1]) / 2, (tops[-1] - lows[-1]) / 2
    path([ahead(z + EXTENSION * math.cos(t), y + middle + half * math.sin(t))
          for t in (math.radians(90 - 180 * i / 24) for i in range(25))], "outer", True)
    path([ahead(place[0], place[2]) for place in stations], "chord")
    for place in stations:
        guide.dot(ahead(place[0], place[2]))
    for end, row, words in ((1000, 700, "Half span 1000 mm"),
                            (1000 + EXTENSION, 730, "Half span with the tip 1020 mm")):
        a, b = ahead(0, 0)[0], ahead(end, 0)[0]
        dimension((a, row), (b, row), words, ((a + b) / 2, row - 6))
    for z, row in ((0, 730), (1000, 700), (1000 + EXTENSION, 730)):
        path([(ahead(z, 0)[0], 655 if z == 0 else 570), (ahead(z, 0)[0], row + 6)], "ghost")
    text(left, 765, "Every span is square to the root, whatever the sweep and the dihedral. "
         "The wingtip's Extension, here 20 mm, comes on top.", "", "start")
    write("sections-and-measures.svg",
          "A wing of three panels from above and from the front: the stations' chords and "
          "profiles, the spans, the sweep and dihedral angles and the rounded wingtip",
          1100, 785)


# ---- An elliptical chord and an aligned tip ----

def chord_and_alignment():
    scale = 1.1

    def panel(left, top, span, chords, sweep):
        """The place on the picture of a point of the chord, by the distance
        along the span and the chord there; its quarter chord is swept."""
        slope = math.tan(math.radians(sweep))

        def at(z, share, arc_of=False):
            s = z / span
            inner, outer = chords
            chord = math.sqrt((1 - s * s) * inner**2 + s * s * outer**2) if arc_of else inner + s * (outer - inner)
            return left + z * scale, top + (z * slope + (share - 0.25) * chord) * scale
        return at

    text(80, 30, "Chord Distribution, from above", "head", "start")
    at = panel(80, 130, 330, (180, 60), 5)
    steps = [330 * i / 48 for i in range(49)]
    path([at(z, 0, True) for z in steps] + [at(z, 1, True) for z in reversed(steps)], "body", True)
    for share in (0, 1):
        path([at(0, share), at(330, share)], "ghost")
    path([at(0, 0.25), at(330, 0.25)], "chord")
    for z, chord, words in ((0, 180, "Inner chord"), (330, 60, "Outer Chord")):
        a, b = at(z, 0), at(z, 1)
        x = a[0] - 12 if z == 0 else a[0] + 12
        dimension((x, a[1]), (x, b[1]), f"{chord} mm", (x + (-6 if z == 0 else 8), (a[1] + b[1]) / 2 + 4),
                  "end" if z == 0 else "start")
        if z:
            text(x + 8, (a[1] + b[1]) / 2 - 13, words, "small", "start")
    text(at(165, 0.25)[0], at(165, 0.25)[1] + 24, "the line that Sweep Of names stays straight", "small")
    low = at(215, 1, True)
    text(low[0] + 6, low[1] + 22, "Elliptical", "value", "start")
    mid = at(130, 1)
    text(mid[0], mid[1] - 9, "Linear", "small")

    def aligned(left, top, share, name):
        span, extension = 170, 75
        at = panel(left, top, span, (150, 100), 12)
        path([at(z, part) for z, part in ((0, 0), (span, 0), (span, 1), (0, 1))], "body", True)
        edges = [[], []]
        for i in range(49):
            w = math.sin(math.pi * i / 96)
            for edge, part in zip(edges, (0, 1)):
                on, line = at(span + extension * w, part), at(span + extension * w, share)
                edge.append((on[0], line[1] + math.sqrt(1 - w * w) * (on[1] - line[1])))
        path(edges[0] + edges[1][::-1], "tip", True)
        path([at(0, share), at(span + extension, share)], "axis")
        end = at(span + extension, share)
        guide.dot(end)
        text(end[0] + 14, end[1] + 4, "the tip's end", "small", "start")
        text(at(0, 0)[0], at(0, 0)[1] - 12, f"Tip Alignment: {name}", "value", "start")

    text(620, 30, "An Elliptical wingtip, from above", "head", "start")
    aligned(620, 120, 0.25, "Quarter Chord")
    aligned(620, 340, 1.0, "Trailing Edge")
    write("chord-and-alignment.svg",
          "A panel with an elliptical chord beside the same one with a linear chord, and an "
          "elliptical wingtip that ends on the line of the quarter chords and on the trailing "
          "edge's", 1050, 480)


# ---- Eleven ribs ----

def chord_at(z):
    return 300 - 0.1 * z if z <= 600 else 240 - 0.225 * (z - 600)


def opening(points, center, scale, style):
    path([(center[0] + scale * x, center[1] - scale * y) for x, y in points], style, True)


def eleven_ribs():
    scale, left, top = 0.95, 80.0, 130.0

    def above(z, share):
        return left + z * scale, top + (share - 0.25) * chord_at(z) * scale

    text(left, 30, "From above: Panel 1 of 600 mm and Panel 2 of 400 mm", "head", "start")
    path([above(z, 0) for z in (0, 600, 1000)] + [above(z, 1) for z in (1000, 600, 0)], "outer", True)
    path([above(600, 1), above(600, 1.12)], "ghost")
    for i in range(11):
        # The two at the ends lie inside the wing, the others on their place.
        thick = 3 if i == 0 else 2
        z = {0: 1.5, 10: 999}.get(i, 100 * i)
        path([above(z - thick / 2, 0), above(z + thick / 2, 0),
              above(z + thick / 2, 1), above(z - thick / 2, 1)], "ply" if i == 0 else "rib", True)
        text(above(z, 0)[0], above(z, 0)[1] - 10, f"Rib {i + 1}", "small")
    for share, wide, style in ((0.30, 12, "tube"), (0.65, 3, "bar")):
        for a, b in ((0, 600), (600, 1000)):
            corners = []
            for z, sign in ((a, -1), (b, -1), (b, 1), (a, 1)):
                x, y = above(z, share)
                corners.append((x, y + sign * wide * scale / 2))
            path(corners, style, True)
    text(above(1000, 0.3)[0] + 10, above(1000, 0.3)[1] + 4, "Main Spar, 30 %", "small", "start")
    text(above(1000, 0.65)[0] + 10, above(1000, 0.65)[1] + 4, "Rear Spar, 65 %", "small", "start")
    row = top + 262
    for a, b, words in ((0, 600, "6 spaces of 100 mm"), (600, 1000, "4 spaces of 100 mm")):
        dimension((left + a * scale, row), (left + b * scale, row), words,
                  (left + (a + b) / 2 * scale, row + 18))

    # Rib 4, 300 mm out, seen along the span.
    chord, big = chord_at(300), 3.2
    x0, y0 = 90.0, 610.0
    text(left, 460, "Rib 4, 300 mm from the root: a chord of 270 mm", "head", "start")
    upper, lower = section("2412")
    path([(x0 + big * chord * x, y0 - big * chord * y) for x, y in upper[::-1] + lower[1:]], "rib", True)
    centers = [(share * chord, (height(upper, share) + height(lower, share)) / 2 * chord)
               for share in (0.30, 0.65)]
    circle = [(math.cos(math.pi * i / 36), math.sin(math.pi * i / 36)) for i in range(72)]
    corners = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
    round_at, square_at = [(x0 + big * x, y0 - big * y) for x, y in centers]
    opening([(6.15 * c, 6.15 * s) for c, s in circle], round_at, big, "hole")
    opening([(6 * c, 6 * s) for c, s in circle], round_at, big, "tube")
    opening([(5 * c, 5 * s) for c, s in circle], round_at, big, "hole")
    opening([(1.6 * a, 3.1 * b) for a, b in corners], square_at, big, "hole")
    opening([(1.5 * a, 3.0 * b) for a, b in corners], square_at, big, "bar")
    for at, share, lines in (
            (round_at, "30 %", ("Tube of 12 mm, wall 1 mm", "Hole of 12.3 mm")),
            (square_at, "65 %", ("Bar of 3 × 6 mm", "Hole of 3.2 × 6.2 mm"))):
        path([(at[0], at[1] + 25), (at[0], y0 + 62)], "ghost")
        for i, words in enumerate(lines):
            text(at[0], y0 + 78 + 17 * i, words, "value" if i else "")
        dimension((x0, y0 - 90 if share == "30 %" else y0 - 112),
                  (at[0], y0 - 90 if share == "30 %" else y0 - 112), f"{share} of the chord",
                  ((x0 + at[0]) / 2, y0 - 95 if share == "30 %" else y0 - 117))
    path([(x0, y0 - 5), (x0, y0 - 118)], "ghost")
    for at, tall in ((round_at, 96), (square_at, 118)):
        path([(at[0], at[1] - 25), (at[0], y0 - tall)], "ghost")
    write("ribs-and-spars.svg",
          "A half wing from above with eleven ribs and two spars, and its fourth rib with the "
          "holes for both spars", 1160, 720)


# ---- The skin's allowance ----

def skin():
    lean, allowance = math.radians(25), 60.0
    along = (math.cos(lean), -math.sin(lean))
    square = (math.sin(lean), math.cos(lean))
    text(40, 30, "A cut along the span through the upper skin, seen from the front", "head", "start")

    def on(t, depth):
        return 330 + t * along[0] + depth * square[0], 190 + t * along[1] + depth * square[1]

    path([on(-300, 0), on(300, 0), on(300, allowance), on(-300, allowance)], "skin", True)
    text(*on(-235, 36), "skin", "small")
    text(on(215, -14)[0], on(215, -14)[1], "the wing's surface", "small", "end")
    # The rib stands parallel to the root; its top is where its middle plane
    # cuts the surface moved in.
    down = allowance / math.cos(lean)
    top = 190 + down
    path([(312, top), (348, top), (348, 400), (312, 400)], "rib", True)
    text(330, 418, "rib", "small")
    path([(330, 170), (330, 400)], "chord")
    dimension((330, 190), (330, top), "in the rib's plane", (356, 272), "start")
    foot = on(110, 0), on(110, allowance)
    dimension(foot[0], foot[1], "Upper Skin", (foot[1][0] - 2, foot[1][1] + 20), "start")
    lines = [
        ("Upper Skin", "is the distance square to the surface."),
        ("In the rib's plane", "the distance is larger: the skin divided by"),
        ("", "the cosine of the angle that the surface leans."),
        ("", ""),
        ("Leans 12°", f"2 mm of skin is {2 / math.cos(math.radians(12)):.2f} mm in the rib's plane"),
        ("Leans 25°", f"2 mm of skin is {2 / math.cos(lean):.2f} mm (as drawn)"),
    ]
    for i, (name, words) in enumerate(lines):
        if name:
            text(660, 190 + 22 * i, name, "value", "start")
        text(790, 190 + 22 * i, words, "", "start")
    write("skin-allowance.svg",
          "The allowance for a skin square to a leaning surface, and the larger distance in the "
          "plane of a rib", 1120, 435)


if __name__ == "__main__":
    three_panels()
    chord_and_alignment()
    eleven_ribs()
    skin()
