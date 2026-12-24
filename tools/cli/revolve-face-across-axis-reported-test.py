# SPDX-License-Identifier: MIT
"""Revolve of a body face that reaches past the revolve axis, on the
reported design of MitCad Cloud report #2269 (mitcad#5888; never committed).

The design is the reporter's in `cloud-2269/` under MITCAD_MITCAD_REPORTED,
found by its content id or by the id of the report's archive that holds it,
copied into the work folder. It holds a channel (Sketch1's outline extruded
by Extrude1), split by Plane1 (SplitBody1) into Body1 (F2.b0) and Body2
(F4.b0), and Body1 turned by Move1 (d3, -23 degrees) about the split face's
edge on the outer wall c2 (sketch x = 0). The outline's c20 leans out from
the top of c2 past that line, so the split faces reach a little (about
0.64 mm) past the axis: before mitcad#5888 Revolve of Body1's split face
about the edge failed ("the face crosses the revolve axis") with Extent To
Object and Angle alike.

The checks, each by mitcad-cli run on the design with the real kernel:

- Revolve of Body1's split face about Move1's edge, Join, Extent To Object
  with Body2's split face (its surface continued past its edges, as To
  Selected Face): it previews and commits; the bodies are one valid solid;
  d3 set to -30 degrees turns the bend with it;
- the same with Extent Angle -d3 (d3 is negative, the turn back the
  positive way): the same volumes.

The volume of the joined solid: the outline's area times the length, plus
the wedge the part of the face on the far side of the axis from the
sliver sweeps (Pappus: the angle times its first moment about the axis),
less the overlap of the two pieces where Move1 turned Body1's sliver into
Body2 (at each height, the kite between the two sliver strips of width a:
a^2 tan(angle / 2), so 2 tan(angle / 2) times the sliver's first moment);
the sliver's own wedge lies in that overlap.

Skipped when the folder or the design is not there.

  python3 revolve-face-across-axis-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, feature, find_design, load, run, value

FOLDER = "cloud-2269"
DESIGN = "f674988e"  # design.mitcad
ARCHIVE = "75520e84"  # the report's archive that holds it
SKIP = "revolve face across axis reported: skipped"

TURNED = "F2.b0"  # Body1, turned by Move1
STILL = "F4.b0"  # Body2
REVOLVE = "F6"
TOLERANCE = 1e-5  # relative
OUTLINE = ["c2", "c6", "c8", "c10", "c12", "c14", "c16", "c18", "c20"]


def outline(design):
    """Sketch1's outline as a closed polygon of sketch points, its lines
    chained end to end."""
    sketch = feature(design, "Sketch1")
    points = {e["id"]: e["at"] for e in sketch.get("entities", []) if e.get("type") == "point"}
    lines = {e["id"]: (e["start"], e["end"]) for e in sketch.get("entities", []) if e.get("type") == "line"}
    check(all(c in lines for c in OUTLINE), f"Sketch1 has not the lines {OUTLINE}")
    chain = list(lines[OUTLINE[0]])
    for c in OUTLINE[1:]:
        start, end = lines[c]
        if start == chain[-1]:
            chain.append(end)
        elif end == chain[-1]:
            chain.append(start)
        else:
            check(False, f"Sketch1's {c} does not continue the outline")
    check(chain[-1] == chain[0], "Sketch1's outline is not closed")
    return [tuple(points[p]) for p in chain[:-1]]


def clipped(polygon, sign):
    """The polygon's part on the side of x = 0 where sign * x >= 0."""
    out = []
    for i, p in enumerate(polygon):
        q = polygon[(i + 1) % len(polygon)]
        inside_p = sign * p[0] >= 0.0
        inside_q = sign * q[0] >= 0.0
        if inside_p:
            out.append(p)
        if inside_p != inside_q:
            t = p[0] / (p[0] - q[0])
            out.append((0.0, p[1] + t * (q[1] - p[1])))
    return out


def area_and_moment(polygon):
    """The polygon's area and its first moment about the line x = 0 (the
    integral of |x| over it, for a polygon on one side of the line)."""
    area = 0.0
    moment = 0.0
    for i, (x0, y0) in enumerate(polygon):
        x1, y1 = polygon[(i + 1) % len(polygon)]
        cross = x0 * y1 - x1 * y0
        area += cross / 2.0
        moment += (x0 + x1) * cross / 6.0
    if area < 0.0:
        area, moment = -area, -moment
    return area, abs(moment)


def joined_volume(polygon, length, angle):
    """The volume of the pieces joined with the revolution's wedge, for the
    turn `angle` (radians, positive)."""
    area, _ = area_and_moment(polygon)
    _, wide = area_and_moment(clipped(polygon, 1.0))
    _, sliver = area_and_moment(clipped(polygon, -1.0))
    return area * length + angle * wide - 2.0 * math.tan(angle / 2.0) * sliver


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
    return {"type": "revolve", "profile_face": {"body": TURNED, "face": face}, "axis": axis,
            "extent": extent, "operation": "join"}


def bend(volume):
    """The steps that expect the Revolve ok and one valid body of `volume`."""
    return [
        {"expect": {"feature": REVOLVE, "status": "ok"}},
        {"expect": {"bodies": 1}},
        {"expect": {"body": TURNED, "volume": volume, "tolerance": TOLERANCE}},
        {"expect": {"query": {"query": "check_geometry", "bodies": [TURNED], "intersections": False},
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
    check(move.get("bodies") == [TURNED], f"Move1 does not turn Body1: {move.get('bodies')}")
    check(abs(value(stored, "d3") - math.radians(-23.0)) < 1e-12, "d3 is not -23 degrees")
    axis = move["transform"]["axis"]
    polygon = outline(stored)
    reach = -min(x for x, _ in polygon)
    check(0.5 < reach < 1.0, f"the outline reaches {reach} mm past the axis line, not about 0.64")
    length = value(stored, feature(stored, "Extrude1")["extent"]["distance"])
    at23 = joined_volume(polygon, length, math.radians(23.0))
    at30 = joined_volume(polygon, length, math.radians(30.0))

    _, answers = run(options.cli, work, "faces", design, [],
                     query=[{"query": "faces", "body": TURNED}, {"query": "faces", "body": STILL}])
    turned = split_face(answers[0], TURNED)
    still = split_face(answers[1], STILL)

    # To Object, Body2's facing end; d3 -30 degrees.
    up_to = revolve(turned, axis, {"type": "to_object", "object": {"type": "face", "body": STILL, "face": still}})
    steps = ([{"preview": {"cmd": "add_feature", "def": up_to}},
              {"cmd": "add_feature", "def": up_to}]
             + bend(at23)
             + [{"cmd": "set_parameter", "name": "d3", "expression": "-30 deg"}]
             + bend(at30))
    run(options.cli, work, "to-object", design, steps)
    print(f"ok   to Body2's end: one body of {at23:.3f} mm3 at 23 degrees, {at30:.3f} mm3 at 30")

    # The angle control, the turn back by -d3: the same bend.
    by_angle = revolve(turned, axis, {"type": "angle", "angle": "-d3"})
    steps = ([{"preview": {"cmd": "add_feature", "def": by_angle}},
              {"cmd": "add_feature", "def": by_angle}]
             + bend(at23)
             + [{"cmd": "set_parameter", "name": "d3", "expression": "-30 deg"}]
             + bend(at30))
    run(options.cli, work, "angle", design, steps)
    print("ok   the angle control: the same volumes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
