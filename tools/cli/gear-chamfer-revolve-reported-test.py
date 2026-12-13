# SPDX-License-Identifier: MIT
"""A gear chamfered by a full Revolve Cut, on the reported design of GitHub
mitcad/Mitcad#1578 (mitcad#4527; never committed), with the real kernel.

The design is the `.mitcad` file inside the report's archive in
`github-1578/` under MITCAD_MITCAD_REPORTED, found by its content id or by
the archive's, copied into the work folder. Its gear component holds Gear1
(13 teeth, module 1, 5 mm face width, axis along x), Sketch4 on XY and
Revolve1: a full turn about the x axis of a triangle whose 45 degree side
chamfers the gear's end, a Cut with an automatic scope in the gear's
component that leaves the motor's component out. Sketch4 also holds a
reference line projected from a tooth's tip edge, which crosses the
triangle's slanted side 2.8 mm along the axis from its start, so the
profile's slanted side is two edges and the revolution two faces of one
cone.

The Cut's face merge (OCCT's ShapeUpgrade_UnifySameDomain, as the boolean's
SimplifyResult runs it) joined each tooth's two chamfer pieces into one
face but moved the second piece's boundary onto the first one's cone by
the distance along the axis, not along the cone's slant line: 1.16 mm off.
The checker passed the gear, but the edges across the tooth tips had a
tolerance longer than themselves (Check Geometry: twelve collapsed edges),
the gear lacked 17.6 mm3 (3 %), its centre of mass lay 0.023 mm off the
axis, and the shaded view left triangles of the chamfers open at the tips.
Port patch 4527 moves a cone's faces along the slant line.

The reference is the same design with the reference line unlinked and
ending before the slanted side (Sketch4's points left where they are), so
the side is one edge and the Cut meets one cone face. The cases:

- reference: the gear valid (Check Geometry finds nothing invalid and no
  opening), its volume and centre of mass kept;
- opened: the reported design as saved and recomputed on opening: Revolve1
  ok, the gear valid, its volume the reference's (relative 1e-6), its
  centre of mass on the axis (within 1e-4 mm), and every other body of the
  design (the motor's, which the scope leaves out, and the frame's) as it
  is before Revolve1 (the marker set before it);
- edited: Revolve1 and Sketch4 edited with their saved definitions, as
  the report's session confirmed them, and the design recomputed: the
  same; saved;
- reopened: the saved design opened again: the same.

Skipped when the folder or the design is not there.

  python3 gear-chamfer-revolve-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import copy
import json
import math
import os

from reported_designs import check, feature, find_design, load, run

FOLDER = "github-1578"
DESIGN = "3b612ee1"  # the design in the report's archive
ARCHIVE = "d079c1bb"  # the report's archive
SKIP = "gear chamfer revolve reported: skipped"

GEAR = "F28.b0"
SKETCH = "F29"
REVOLVE = "F30"
# The profile of the reference: the triangle with its slanted side whole.
WHOLE_SIDE = "r{c7[c12+c14,c10],c10[c7,c12],c12[c10,c7+c14]}"
# Where the reference's reference line ends (before the slanted side,
# which it crosses at x = 3.7 in the design).
LINE_END = 3.0
RELATIVE = 1e-6
OFF_AXIS = 1e-4
# The file's fields that are the timeline's, not the definition's.
TIMELINE = ("uid", "name", "suppressed", "suppressed_when", "component", "visible",
            "display_size", "import_note", "acknowledged_warning", "split_pieces")

CHECK = {"query": "check_geometry", "bodies": [GEAR], "gap": 0.05, "small": 0.01,
         "intersections": True}
CLEAN = {"expect": {"query": CHECK, "result": {"counts": {"invalid": 0, "opening": 0}}}}
REVOLVE_OK = {"expect": {"feature": "Revolve1", "status": "ok"}}
BODIES = {"query": "bodies", "properties": True}


def definition(entry):
    """A feature's definition as its panel's edit sends it: the file's
    entry without its timeline fields."""
    return {k: v for k, v in entry.items() if k not in TIMELINE}


def reference(reported, path):
    """The reported design with Sketch4's reference line unlinked and
    ending before the slanted side, the point the construction line meets
    on it held where it is, and Revolve1's profile the whole triangle."""
    design = copy.deepcopy(reported)
    sketch = feature(design, "Sketch4")
    held = False
    for entity in sketch["entities"]:
        if entity["id"] == "p3":
            entity["at"][0] = LINE_END
        if entity["id"] == "p18":
            entity["fixed"] = True
            held = True
    check(held, "Sketch4 has no point p18 on its reference line")
    sketch["projections"] = [p for p in sketch.get("projections", []) if "c1" not in p["entities"]]
    sketch["constraints"] = [c for c in sketch.get("constraints", []) if c["id"] != "k7"]
    for step in sketch.get("steps", []):
        step["constraints"] = [c for c in step.get("constraints", []) if c != "k7"]
    feature(design, "Revolve1")["profiles"][0]["region"] = WHOLE_SIDE
    with open(path, "w", encoding="utf-8") as f:
        json.dump(design, f, indent=1)
    return path


def bodies(case, answer):
    """{uid: (volume, center)} of a bodies query's answer."""
    found = {}
    for body in answer if isinstance(answer, list) else answer.get("bodies", []):
        found[body["uid"]] = (float(body["volume"]), [float(x) for x in body["center"]])
    check(GEAR in found, f"{case}: the design has no gear body {GEAR}")
    return found


def near(a, b):
    return abs(a - b) <= RELATIVE * max(abs(a), abs(b))


def gear_case(cli, work, case, design, steps, reference_volume, before, save=None):
    """The steps, then the gear checked: Revolve1 ok, valid (in the
    script), its volume the reference's, its centre of mass on the axis,
    the other bodies as they were before Revolve1."""
    _, answer = run(cli, work, case, design, steps + [REVOLVE_OK, CLEAN], query=BODIES, save=save)
    found = bodies(case, answer)
    volume, center = found[GEAR]
    off_axis = math.hypot(center[1], center[2])
    check(near(volume, reference_volume),
          f"{case}: the gear's volume is {volume:.4f} mm3, not the reference's {reference_volume:.4f} mm3")
    check(off_axis <= OFF_AXIS, f"{case}: the gear's centre of mass lies {off_axis:.6f} mm off its axis")
    for uid, (other, _) in before.items():
        if uid == GEAR:
            continue
        check(uid in found, f"{case}: the body {uid} is gone")
        check(near(found[uid][0], other),
              f"{case}: the body {uid} has {found[uid][0]:.4f} mm3, {other:.4f} mm3 before Revolve1")
    print(f"ok   {case}: the gear valid, {volume:.4f} mm3, on its axis; "
          f"{len(before) - 1} other bodies as before Revolve1")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    reported = load(design)
    names = [f.get("name") for f in reported.get("features", [])]
    check("Revolve1" in names and names[-1] == "Revolve1", "Revolve1 is not the design's last feature")
    revolve = feature(reported, "Revolve1")
    check(revolve["type"] == "revolve" and revolve["extent"]["type"] == "full"
          and revolve["operation"] == "cut", "Revolve1 is not a full Revolve Cut")
    check("[c1," in revolve["profiles"][0]["region"],
          "Revolve1's profile does not have its slanted side in two edges")

    # Before Revolve1: the bodies the Cut must leave alone.
    _, answer = run(options.cli, work, "before", design,
                    [{"cmd": "set_marker", "position": names.index("Revolve1")}], query=BODIES)
    before = bodies("before", answer)

    # The reference: the slanted side one edge.
    plain = reference(reported, os.path.join(work, "reference.mitcad"))
    _, answer = run(options.cli, work, "reference", plain, [REVOLVE_OK, CLEAN], query=BODIES)
    reference_volume, center = bodies("reference", answer)[GEAR]
    check(reference_volume < before[GEAR][0] - 1.0, "the reference's Cut took nothing off the gear")
    check(math.hypot(center[1], center[2]) <= OFF_AXIS, "the reference gear's centre of mass is off its axis")
    print(f"ok   reference: the gear valid, {reference_volume:.4f} mm3")

    gear_case(options.cli, work, "opened", design, [], reference_volume, before)
    edits = [{"cmd": "edit_feature", "uid": REVOLVE, "def": definition(revolve)},
             {"cmd": "edit_feature", "uid": SKETCH, "def": definition(feature(reported, "Sketch4"))},
             {"cmd": "recompute", "all": True}]
    saved = os.path.join(work, "edited.mitcad")
    gear_case(options.cli, work, "edited", design, edits, reference_volume, before, save=saved)
    gear_case(options.cli, work, "reopened", saved, [], reference_volume, before)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
