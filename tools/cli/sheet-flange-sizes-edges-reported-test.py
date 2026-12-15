# SPDX-License-Identifier: MIT
"""A Flange on several edges shows its Angle and Length in the view, on
the reported design of MitCad Cloud report #1877 (mitcad#4727, after
mitcad#3717; never committed), built by the real kernel.

The design is the reporter's in `cloud-1877/` under MITCAD_MITCAD_REPORTED,
found by its content id (the design's or its archive's), copied into the
work folder. Its SheetFlange1 is Inside at -90 degrees with Inner Length
22 mm on four edges (its Edge list: `boundary` and three `boundaries`).
The report: while the flange is edited, only the shown sketch's
dimensions are in the view, not the flange's Angle and Length.

mitcad-cli run opens the design and previews SheetFlange1's edit with its
own definition as the Flange panel does (`--preview`); the answer's
`flange_sizes` is what the panel draws in the view:

- `angle` and `length` are there, no offsets or relief (their fields are
  hidden for several edges);
- they are on the first edge of the Edge list, drawn as for a flange on
  that edge alone: the ring's axis along the bend's axis of the same
  flange previewed on its first edge only, the Length's line along the
  wall's side of it, the same way;
- Angle turns the panel's flat continuation about the edge onto the
  wall's direction (Length's);
- with Length 30 in the panel, the Length is measured from the same line
  the same way, the Angle's ring where it was.

Skipped when the folder or the design is not there.

  python3 sheet-flange-sizes-edges-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import copy
import math
import os
import sys

from reported_designs import check, feature, find_design, load, off_line, run, turned, value

FOLDER = "cloud-1877"
DESIGN = "f84cbe96"  # the design
ARCHIVE = "c51834f5"  # the report's archive holding it
SKIP = "sheet flange sizes edges reported: skipped"

AT = 1e-6  # mm


def dot(a, b):
    return sum(a[i] * b[i] for i in range(3))


def text(p):
    return "(" + ", ".join(f"{v:.6f}" for v in p) + ")"


def sizes(cli, work, case, design, uid, definition, ok=True):
    """The flange's sizes in the preview of its edit with `definition`."""
    preview, _ = run(cli, work, case, design, [],
                     preview={"cmd": "edit_feature", "uid": uid, "def": definition})
    if ok:
        check(preview.get("status") == "ok",
              f"{case}: the preview is {preview.get('status')}: {preview.get('error')}")
    found = preview.get("flange_sizes")
    check(isinstance(found, dict), f"{case}: the preview reports no flange sizes")
    for size in ("angle", "length"):
        check(isinstance(found.get(size), dict),
              f"{case}: the {size} is missing: {sorted(found)}")
    return found


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = load(design)
    flange = feature(stored, "SheetFlange1")
    check(flange.get("type") == "sheet_flange", f"SheetFlange1 is a {flange.get('type')}")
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
    check(abs(angle + math.pi / 2.0) <= 1e-9, f"SheetFlange1's angle is {math.degrees(angle)}")
    check(d.get("position") == "inside", f"SheetFlange1 is {d.get('position')}")
    length_value = value(stored, d["length"]["value"])
    check(d["length"].get("mode") == "inner" and abs(length_value - 22.0) <= 1e-9,
          f"SheetFlange1's length is {d['length']}")
    check(len(d.get("boundaries") or []) == 3,
          f"SheetFlange1 has {len(d.get('boundaries') or [])} further edges, not 3")

    found = sizes(options.cli, work, "as-saved", design, uid, d)
    extra = [s for s in ("start", "end", "relief_width", "relief_depth") if s in found]
    check(not extra, f"as-saved: sizes of a flange on one edge listed: {extra}")
    ring, length = found["angle"], found["length"]
    print("ok   Angle and Length listed for the flange on four edges, no offsets or relief")

    # The same flange on its first edge alone: its sizes as mitcad#3717
    # draws them (also when that flange fails after its bend is placed).
    alone = copy.deepcopy(d)
    alone.pop("boundaries", None)
    one = sizes(options.cli, work, "first-edge", design, uid, alone, ok=False)
    axis = one["angle"]["axis"]
    check(abs(abs(dot(ring["axis"], axis)) - 1.0) <= AT,
          f"Angle's axis {text(ring['axis'])} is not along the first edge's {text(axis)}")
    check(off_line(ring["origin"], one["angle"]["origin"], axis) <= AT,
          f"Angle's ring at {text(ring['origin'])} is off the first edge's bend axis "
          f"through {text(one['angle']['origin'])}")
    check(math.dist(length["direction"], one["length"]["direction"]) <= AT,
          f"Length runs {text(length['direction'])}, not as on the first edge "
          f"{text(one['length']['direction'])}")
    check(off_line(length["origin"], one["length"]["origin"], axis) <= AT,
          f"Length starts at {text(length['origin'])}, off the first edge's line through "
          f"{text(one['length']['origin'])}")
    print("ok   Angle and Length on the first edge, as for a flange on that edge alone")
    wall = turned(ring["reference"], ring["axis"], angle)
    check(math.dist(wall, length["direction"]) <= AT,
          f"Angle turns {text(ring['reference'])} onto {text(wall)}, not onto the wall's "
          f"direction {text(length['direction'])}")
    check(abs(dot(length["direction"], ring["axis"])) <= AT,
          f"Length runs {text(length['direction'])}, not square to the edge")
    print("ok   Angle turns the panel onto the wall, Length square to the edge along it")

    # A change in the panel: Length 30.
    changed = copy.deepcopy(d)
    changed["length"]["value"] = 30.0
    longer = sizes(options.cli, work, "length-30", design, uid, changed)
    again = longer["length"]
    check(math.dist(again["direction"], length["direction"]) <= AT,
          f"length-30: Length runs {text(again['direction'])}, not {text(length['direction'])}")
    check(off_line(again["origin"], length["origin"], ring["axis"]) <= AT,
          f"length-30: Length starts at {text(again['origin'])}, off the line through "
          f"{text(length['origin'])}")
    check(off_line(longer["angle"]["origin"], ring["origin"], ring["axis"]) <= AT,
          f"length-30: Angle's ring at {text(longer['angle']['origin'])}, off its bend axis")
    print("ok   Length 30: measured from the same line the same way, the Angle where it was")
    return 0


if __name__ == "__main__":
    sys.exit(main())
