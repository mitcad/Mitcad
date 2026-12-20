# SPDX-License-Identifier: MIT
"""Revolve of a body face up to an object, on the reported design of MitCad
Cloud report #2202 (mitcad#5751; never committed).

The design is the reporter's in `cloud-2202/` under MITCAD_MITCAD_REPORTED,
found by its content id or by the id of the report's archive that holds it,
copied into the work folder. It holds a hollow rectangular tube (Sketch1's
two rectangles extruded 129 mm by Extrude1), split by Plane1 (SplitBody1)
into Body1 (F2.b0, below) and Body2 (F4.b0, above), and Body2 turned by
Move1 (d3, 37 degrees) about the split face's edge on the outer side c1.
The report: the gap could be filled by Revolve with the angle typed in, but
Revolve's Extent To Object with Body2's facing end failed.

The checks, each by mitcad-cli run on the design with the real kernel:

- Revolve of Body1's split face about Move1's edge, Join, Extent To Object
  with Body2's split face (its surface continued past its edges, as To
  Selected Face): it previews and commits; the bodies are one valid solid
  of the tube's volume plus the wedge (Pappus: the angle times the face's
  first moment about the edge); d3 set to 30 degrees turns the bend with
  it; the design saved;
- the same with Extent Angle d3 (the angle control): the same volumes;
- the saved design opened again: the bend as saved, d3 back to 37 degrees,
  and the Revolve edited to end at Body2 as a body: the same bend.

Skipped when the folder or the design is not there.

  python3 revolve-face-to-object-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, feature, find_design, load, run, value

FOLDER = "cloud-2202"
DESIGN = "a22a70bc"  # design.mitcad
ARCHIVE = "0177c26d"  # the report's archive that holds it
SKIP = "revolve face to object reported: skipped"

LOWER = "F2.b0"  # Body1
UPPER = "F4.b0"  # Body2
REVOLVE = "F6"
TOLERANCE = 1e-6  # relative


def the_tube(design):
    """The tube's cross-section from Sketch1 (on XY, extruded along +Z by
    Extrude1): its area and its first moment about the line y = 0 (the
    outer side c1, where Move1's edge lies), and the tube's length."""
    sketch = feature(design, "Sketch1")
    check(sketch.get("plane") == "xy", f"Sketch1 is on {sketch.get('plane')}, not XY")
    points = {e["id"]: e["at"] for e in sketch.get("entities", []) if e.get("type") == "point"}
    rectangles = [step["entities"] for step in sketch.get("steps", []) if step.get("kind") == "rectangle"]
    check(len(rectangles) == 2, f"Sketch1 has {len(rectangles)} rectangles, not 2")
    boxes = []
    for entities in rectangles:
        corners = [points[e] for e in entities if e in points]
        xs = [c[0] for c in corners]
        ys = [c[1] for c in corners]
        boxes.append((min(xs), min(ys), max(xs), max(ys)))
    boxes.sort(key=lambda b: (b[2] - b[0]) * (b[3] - b[1]), reverse=True)
    (ox0, oy0, ox1, oy1), (ix0, iy0, ix1, iy1) = boxes
    check(abs(oy0) < 1e-9, f"the outer side c1 is at y = {oy0}, not 0")
    outer = (ox1 - ox0) * (oy1 - oy0)
    inner = (ix1 - ix0) * (iy1 - iy0)
    moment = outer * (oy0 + oy1) / 2.0 - inner * (iy0 + iy1) / 2.0
    length = value(design, feature(design, "Extrude1")["extent"]["distance"])
    return outer - inner, moment, length


def split_face(answer, body):
    """The name of SplitBody1's face (`F4:split…`) of the body, from a
    faces query's answer (an array, or the object of a filtered query)."""
    faces = answer.get("faces", answer) if isinstance(answer, dict) else answer
    found = []
    for face in faces:
        names = [n for n in face.get("names", []) if n.startswith("F4:split")]
        if names:
            found.append(names[0])
    check(len(found) == 1, f"{body} has {len(found)} split faces {found}, not 1")
    return found[0]


def revolve(face, axis, extent):
    return {"type": "revolve", "profile_face": {"body": LOWER, "face": face}, "axis": axis,
            "extent": extent, "operation": "join"}


def to_face(face):
    return {"type": "to_object", "object": {"type": "face", "body": UPPER, "face": face}}


def bend(volume, uid=REVOLVE):
    """The steps that expect the Revolve ok and one valid body of `volume`."""
    return [
        {"expect": {"feature": uid, "status": "ok"}},
        {"expect": {"bodies": 1}},
        {"expect": {"body": LOWER, "volume": volume, "tolerance": TOLERANCE}},
        {"expect": {"query": {"query": "check_geometry", "bodies": [LOWER], "intersections": False},
                    "result": {"bodies": [{"kind": "solid", "valid": True}]}}},
    ]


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
    check(len(stored.get("features", [])) == 5, "the design has more than the reported five features")
    move = feature(stored, "Move1")
    check(move["transform"].get("type") == "rotate" and move["transform"].get("angle") == "d3",
          f"Move1 is not a turn by d3: {move['transform']}")
    axis = move["transform"]["axis"]
    area, moment, length = the_tube(stored)
    tube = area * length
    at37 = tube + math.radians(37.0) * moment
    at30 = tube + math.radians(30.0) * moment
    check(abs(value(stored, "d3") - math.radians(37.0)) < 1e-12, "d3 is not 37 degrees")

    # The split faces: Body1's looks up (+Z), Body2's is its one.
    _, answers = run(options.cli, work, "faces", design, [],
                     query=[{"query": "faces", "body": LOWER, "normal": [0, 0, 1]},
                            {"query": "faces", "body": UPPER}])
    lower = split_face(answers[0], LOWER)
    upper = split_face(answers[1], UPPER)

    # To Object, Body2's facing end; d3 30 degrees; saved.
    up_to = revolve(lower, axis, to_face(upper))
    saved = os.path.join(work, "bent.mitcad")
    steps = ([{"preview": {"cmd": "add_feature", "def": up_to}},
              {"cmd": "add_feature", "def": up_to}]
             + bend(at37)
             + [{"cmd": "set_parameter", "name": "d3", "expression": "30 deg"}]
             + bend(at30))
    run(options.cli, work, "to-object", design, steps, save=saved)
    print(f"ok   to Body2's end: one body of {at37:.3f} mm3 at 37 degrees, {at30:.3f} mm3 at 30")

    # The angle control: the same bend.
    by_angle = revolve(lower, axis, {"type": "angle", "angle": "d3"})
    steps = ([{"cmd": "add_feature", "def": by_angle}]
             + bend(at37)
             + [{"cmd": "set_parameter", "name": "d3", "expression": "30 deg"}]
             + bend(at30))
    run(options.cli, work, "angle", design, steps)
    print("ok   the angle control: the same volumes")

    # Opened again: as saved, d3 back to 37, then up to Body2 as a body.
    check(os.path.isfile(saved), "the design was not saved")
    up_to_body = revolve(lower, axis, {"type": "to_object", "object": {"type": "body", "body": UPPER}})
    steps = (bend(at30)
             + [{"cmd": "set_parameter", "name": "d3", "expression": "37 deg"}]
             + bend(at37)
             + [{"cmd": "edit_feature", "uid": REVOLVE, "def": up_to_body}]
             + bend(at37))
    run(options.cli, work, "reopened", saved, steps)
    print("ok   opened again: the bend as saved, after d3 and after editing the Revolve")
    return 0


if __name__ == "__main__":
    sys.exit(main())
