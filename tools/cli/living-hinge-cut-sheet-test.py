# SPDX-License-Identifier: MIT
"""A Living Hinge on a cut sheet through OCCT (mitcad#7214): what a laser is
given for a plate of 100 x 60 x 3 with a hinge across its middle, its slits
running out at both long sides, in the DXF and the SVG file.

- Slits of 0.2 with a kerf of 0.2: 95 slits, each one line on CUT_INNER from
  the centre of its round end to the other's, or to the plate's edge (1366 mm
  in all, 28 of them to an edge), and the outline one closed rectangle, half
  the kerf outside the plate, on CUT_OUTER.
- Slits of 1 with the same kerf: 28 closed holes on CUT_INNER, half the kerf
  inside each slit's sides (round ends of radius 0.4), and 14 slits that run
  out as notches of the closed outline, their ends of radius 0.4 too.

  python3 living-hinge-cut-sheet-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(90)
REGION = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
EPS = 1e-6


def design(pitch, width, stem):
    return [
        {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 100,
                                       "width": 60, "height": 3, "operation": "new_body"}},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [30, 0], "width": 40, "height": 60},
        {"cmd": "add_feature", "def": {
            "type": "living_hinge", "profiles": [{"sketch": "F2", "region": REGION}], "slit_length": 20,
            "gap": 3, "pitch": pitch, "slit_width": width, "through_all": True, "angle": "90 deg"}},
        {"expect": {"feature": "LivingHinge1", "status": "ok"}},
        {"cmd": "add_cut_sheet", "name": "Plate", "width": 200, "height": 100, "kerf": 0.2, "bodies": ["F1.b0"]},
        {"cmd": "export_cut_sheet", "drawing": "D1", "path": f"{stem}.dxf"},
        {"cmd": "export_cut_sheet", "drawing": "D1", "path": f"{stem}.svg"},
    ]


def entities(path):
    """The entities of a DXF file: type, layer, and their numbers by code."""
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = f.read().splitlines()
    out, inside, entity = [], False, None
    for code, value in zip((v.strip() for v in lines[0::2]), (v.strip() for v in lines[1::2])):
        if code == "0":
            if entity is not None and inside:
                out.append(entity)
            entity = {"type": value}
            if value == "ENDSEC":
                inside = False
        elif code == "2" and entity is not None and entity["type"] == "SECTION":
            inside = value == "ENTITIES"
            entity = None
        elif entity is not None:
            if code == "8":
                entity["layer"] = value
            elif code in ("10", "20", "11", "21", "40", "50", "51"):
                entity[code] = float(value)
    return [e for e in out if e["type"] not in ("SECTION", "ENDSEC")]


def ends(entity):
    if entity["type"] == "LINE":
        return (entity["10"], entity["20"]), (entity["11"], entity["21"])
    if entity["type"] == "ARC":
        return tuple((entity["10"] + entity["40"] * math.cos(math.radians(entity[a])),
                      entity["20"] + entity["40"] * math.sin(math.radians(entity[a]))) for a in ("50", "51"))
    sys.exit(f"an entity that is no line and no arc: {entity}")


def near(a, b, within=1e-5):
    return math.dist(a, b) <= within


def loops(found, what):
    """`found` as closed loops: every end meets exactly one other."""
    left = list(found)
    out = []
    while left:
        run = [left.pop()]
        start, end = ends(run[0])
        while not near(start, end):
            meet = [e for e in left if near(ends(e)[0], end) or near(ends(e)[1], end)]
            if len(meet) != 1:
                sys.exit(f"{what}: {len(meet)} pieces go on from {end}, not one")
            left.remove(meet[0])
            a, b = ends(meet[0])
            end = b if near(a, end) else a
            run.append(meet[0])
        out.append(run)
    return out


def box(found):
    points = [p for e in found for p in ends(e)]
    return tuple(f(p[i] for p in points) for i in (0, 1) for f in (min, max))


def check(good, message):
    if not good:
        sys.exit(message)
    print(f"ok   {message}")


def svg_paths(path, layer):
    with open(path, encoding="utf-8") as f:
        text = f.read()
    group = re.search(rf'<g id="{layer}".*?</g>', text, re.S)
    return re.findall(r' d="([^"]*)"', group.group(0)) if group else []


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    for stem, pitch, width in (("narrow", 1.5, 0.2), ("wide", 3, 1)):
        script = os.path.join(args.work, f"{stem}.json")
        with open(script, "w", encoding="utf-8") as f:
            json.dump(design(pitch, width, stem), f, indent=1)
        r = subprocess.run([os.path.abspath(args.cli), "run", os.path.abspath(script)], cwd=args.work,
                           capture_output=True, text=True, timeout=TIMEOUT)
        if r.returncode != 0:
            sys.exit(f"{stem}: mitcad-cli run failed ({r.returncode}):\n{r.stdout[-2000:]}{r.stderr[-2000:]}")

    # The laser cuts a slit of 0.2 in one pass.
    found = entities(os.path.join(args.work, "narrow.dxf"))
    slits = [e for e in found if e["layer"] == "CUT_INNER"]
    outer = [e for e in found if e["layer"] == "CUT_OUTER"]
    check(len(slits) == 95 and all(e["type"] == "LINE" for e in slits),
          f"slits of 0.2: {len(slits)} entities on CUT_INNER, one line for each of the 95 slits")
    length = sum(math.dist(*ends(e)) for e in slits)
    check(abs(length - 1366) < 1e-3, f"slits of 0.2: {length:.4f} mm of lines, 1366 expected")
    outline = loops(outer, "slits of 0.2, the outline")
    x0, x1, y0, y1 = box(outer)
    check(len(outline) == 1 and len(outer) == 4 and abs(x1 - x0 - 100.2) < EPS and abs(y1 - y0 - 60.2) < EPS,
          f"slits of 0.2: one closed outline of {len(outer)} lines, {x1 - x0:.4f} x {y1 - y0:.4f}")
    # The plate's edge is half the kerf inside the outline.
    at_edge = [e for e in slits if min(abs(p[1] - edge) for p in ends(e) for edge in (y0 + 0.1, y1 - 0.1)) < EPS]
    past = [e for e in slits if any(p[1] < y0 + 0.1 - EPS or p[1] > y1 - 0.1 + EPS for p in ends(e))]
    check(len(at_edge) == 28 and not past, f"slits of 0.2: {len(at_edge)} lines end on the plate's edge, 28 expected")
    svg = os.path.join(args.work, "narrow.svg")
    lines, closed, holes = svg_paths(svg, "SLITS"), svg_paths(svg, "CUT_OUTER"), svg_paths(svg, "CUT_INNER")
    check(len(lines) == 95 and all(d.count("L") == 1 and "Z" not in d for d in lines) and not holes,
          f"slits of 0.2: {len(lines)} open paths of one line in the SVG")
    check(len(closed) == 1 and closed[0].rstrip().endswith("Z"), "slits of 0.2: one closed outline in the SVG")

    # A slit of 1 is a hole for it.
    found = entities(os.path.join(args.work, "wide.dxf"))
    holes = loops([e for e in found if e["layer"] == "CUT_INNER"], "slits of 1, the holes")
    outer = [e for e in found if e["layer"] == "CUT_OUTER"]

    def round_ends(run):
        return [e for e in run if e["type"] == "ARC" and abs(e["40"] - 0.4) < EPS]

    check(len(holes) == 28 and all(len(h) == 4 and len(round_ends(h)) == 2 for h in holes),
          f"slits of 1: {len(holes)} closed holes with ends of radius 0.4, 28 expected")
    sizes = {tuple(round(v, 4) for v in (b[1] - b[0], b[3] - b[2])) for b in map(box, holes)}
    check(sizes == {(0.8, 19.0)}, f"slits of 1: the holes' sides {sizes}, 0.8 apart and 19 long")
    check(len(loops(outer, "slits of 1, the outline")) == 1 and len(round_ends(outer)) == 14,
          f"slits of 1: one closed outline with {len(round_ends(outer))} notches, 14 expected")
    svg = os.path.join(args.work, "wide.svg")
    check(len(svg_paths(svg, "CUT_INNER")) == 28 and not svg_paths(svg, "SLITS"),
          "slits of 1: 28 closed holes and no single line in the SVG")


main()
