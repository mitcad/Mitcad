# SPDX-License-Identifier: MIT
"""A Flange's sizes on the reported design of MitCad Cloud report #1351
(mitcad#3748, after mitcad#3717; never committed), built by the real
kernel.

The design is the reporter's in `cloud-1351/` under MITCAD_MITCAD_REPORTED,
found by its content id, copied into the work folder. Its SheetFlange2 is
Inside at -90 degrees with Inner Length 15 mm, Start Offset 0, End Offset
d2 - 19 mm and its own Round bend relief 12 mm wide and 25 mm deep, on
sheet rules of 3 mm thickness and 1 mm bend radius. The report: Relief
Depth 25 mm measured 23 mm (from the lip's top to the round's centre), and
the wish to see the flange's sizes on the part while its panel is open.

mitcad-cli run opens the design and previews SheetFlange2's edit with its
own definition as the Flange panel does (`--preview`); the answer's
`flange_sizes` is what the panel draws in the view:

- all six sizes are there: Angle, Length, Start Offset, End Offset,
  Relief Width and Relief Depth;
- the offsets run along the edge from its two ends, towards each other;
- Relief Depth runs from the bend's start line, (R + T) tan 45 degrees =
  4 mm inside the edge, square to it, 25 mm to the relief's tip 29 mm
  inside the edge; Relief Width runs 12 mm along that line;
- Length runs square to the edge, and Angle turns the panel's flat
  continuation about the edge onto the wall's direction;
- with Relief Depth 20 in the panel, the depth's tip is 24 mm inside the
  edge, its start where it was.

Skipped when the folder or the design is not there.

  python3 sheet-flange-sizes-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import copy
import math
import os
import sys

from reported_designs import (along, check, feature, find_design, load, off_line, run,
                              turned, value)

FOLDER = "cloud-1351"
DESIGN = "384bcfd4"  # 09 Sheetmetal Oefening.mitcad
SKIP = "sheet flange sizes reported: skipped"

SIZES = ["angle", "length", "start", "end", "relief_width", "relief_depth"]
SETBACK = 4.0  # mm, (R + T) tan 45 degrees with R 1 and T 3
WIDTH = 12.0
DEPTH = 25.0
AT = 1e-6  # mm


def dot(a, b):
    return sum(a[i] * b[i] for i in range(3))


def text(p):
    return "(" + ", ".join(f"{v:.6f}" for v in p) + ")"


def sizes(cli, work, case, design, uid, definition):
    """The flange's sizes in the preview of its edit with `definition`."""
    preview, _ = run(cli, work, case, design, [],
                     preview={"cmd": "edit_feature", "uid": uid, "def": definition})
    check(preview.get("status") == "ok",
          f"{case}: the preview is {preview.get('status')}: {preview.get('error')}")
    found = preview.get("flange_sizes")
    check(isinstance(found, dict), f"{case}: the preview reports no flange sizes")
    missing = [s for s in SIZES if not isinstance(found.get(s), dict)]
    check(not missing, f"{case}: the sizes {missing} are missing: {sorted(found)}")
    return found


def check_depth(case, found, depth):
    """Relief Depth from the bend's start line, SETBACK inside the edge,
    square to it, `depth` long."""
    edge = found["start"]
    line, way = edge["origin"], edge["direction"]
    arrow = found["relief_depth"]
    start = off_line(arrow["origin"], line, way)
    check(abs(start - SETBACK) <= AT,
          f"{case}: Relief Depth starts {start:.6f} mm inside the edge, not {SETBACK} "
          f"(the bend's start line), at {text(arrow['origin'])}")
    check(abs(dot(arrow["direction"], way)) <= AT,
          f"{case}: Relief Depth runs {text(arrow['direction'])}, not square to the edge")
    tip = off_line(along(arrow, depth), line, way)
    check(abs(tip - (SETBACK + depth)) <= AT,
          f"{case}: the relief's tip is {tip:.6f} mm inside the edge, not {SETBACK + depth}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return 0
    stored = load(design)
    flange = feature(stored, "SheetFlange2")
    check(flange.get("type") == "sheet_flange", f"SheetFlange2 is a {flange.get('type')}")
    uid = flange["uid"]
    # Its definition as an edit takes it (parameters by name).
    _, answer = run(options.cli, work, "definition", design,
                    [{"expect": {"feature": uid, "status": "ok"}}],
                    query={"query": "feature", "uid": uid})
    d = answer.get("def")
    check(isinstance(d, dict) and d.get("type") == "sheet_flange",
          f"the feature query gives no flange definition: {answer}")
    # The report's settings, as the design holds them.
    angle = value(stored, d["angle"])
    check(abs(angle + math.pi / 2.0) <= 1e-9, f"SheetFlange2's angle is {math.degrees(angle)}")
    check(d.get("position") == "inside", f"SheetFlange2 is {d.get('position')}")
    check(d["length"].get("mode") == "inner" and abs(value(stored, d["length"]["value"]) - 15.0) <= 1e-9,
          f"SheetFlange2's length is {d['length']}")
    relief = d.get("relief") or {}
    check(relief.get("type") == "round", f"SheetFlange2's relief is {relief}")
    check(abs(value(stored, relief["width"]) - WIDTH) <= 1e-9, f"the relief's width is {relief}")
    check(abs(value(stored, relief["depth"]) - DEPTH) <= 1e-9, f"the relief's depth is {relief}")
    offsets = d.get("offsets") or {}
    start_offset = value(stored, offsets.get("start", 0))
    end_offset = value(stored, offsets.get("end", 0))

    found = sizes(options.cli, work, "as-saved", design, uid, d)
    edge = found["start"]
    line, way = edge["origin"], edge["direction"]
    check(abs(math.sqrt(dot(way, way)) - 1.0) <= AT, f"Start Offset's direction {text(way)}")
    # The offsets along the edge from its two ends, towards each other.
    end = found["end"]
    check(off_line(end["origin"], line, way) <= AT,
          f"End Offset starts at {text(end['origin'])}, off the edge")
    check(abs(dot(end["direction"], way) + 1.0) <= AT,
          f"End Offset runs {text(end['direction'])}, not back along the edge {text(way)}")
    first = along(edge, start_offset)
    last = along(end, end_offset)
    check(dot([last[i] - first[i] for i in range(3)], way) > 0.0,
          f"the flange's ends {text(first)} and {text(last)} are the wrong way round")
    print(f"ok   Start Offset {start_offset:g} and End Offset {end_offset:g} mm along the edge "
          f"from its two ends")
    check_depth("as-saved", found, DEPTH)
    width = found["relief_width"]
    for what, p in (("starts", width["origin"]), ("ends", along(width, WIDTH))):
        inside = off_line(p, line, way)
        check(abs(inside - SETBACK) <= AT,
              f"Relief Width {what} {inside:.6f} mm inside the edge, not on the bend's start line")
    print(f"ok   Relief Depth {DEPTH:g} mm from the bend's start line {SETBACK:g} mm inside the "
          f"edge to the tip {SETBACK + DEPTH:g} mm inside it; Relief Width {WIDTH:g} mm along "
          f"that line")
    length = found["length"]
    check(abs(dot(length["direction"], way)) <= AT,
          f"Length runs {text(length['direction'])}, not square to the edge")
    ring = found["angle"]
    check(abs(abs(dot(ring["axis"], way)) - 1.0) <= AT,
          f"Angle's axis {text(ring['axis'])} is not along the edge")
    wall = turned(ring["reference"], ring["axis"], angle)
    check(math.dist(wall, length["direction"]) <= AT,
          f"Angle turns {text(ring['reference'])} onto {text(wall)}, not onto the wall's "
          f"direction {text(length['direction'])}")
    print("ok   Length square to the edge along the wall; Angle turns the panel onto the wall")

    # A change in the panel: Relief Depth 20.
    changed = copy.deepcopy(d)
    changed["relief"]["depth"] = 20.0
    check_depth("depth-20", sizes(options.cli, work, "depth-20", design, uid, changed), 20.0)
    print("ok   Relief Depth 20: the tip 24 mm inside the edge, from the same start line")
    return 0


if __name__ == "__main__":
    sys.exit(main())
