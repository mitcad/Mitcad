# SPDX-License-Identifier: MIT
"""A Variable Fillet of 0 at the start, 1 mm half way and 0 at the end along
a pointed oval's curved edge, on the reporter's design of MitCad Cloud
report #1383 (mitcad#3850, after mitcad#3798; never committed).

The design is in `cloud-1383/` under MITCAD_MITCAD_REPORTED, found by its
content id (the first 8 hex digits of its SHA-256) or by the report's
archive's, copied or unpacked into the work folder. Body1 is a plate 10
thick on a four-sided outline (Sketch1, Extrude1); Sketch2 on its face
holds two cubic splines that meet at sharp tips (60 degrees), SplitFace1
splits the face along them and Extrude2 cuts the pointed oval between them
3.8 deep (an extrusion of the split face, a pocket); Sketch3 and
BoundarySurface1 make Body2, a surface over the oval. The report asks for a
Variable Fillet 0 -> 1 -> 0 along one of the oval's rim edges (some 34 mm
long), which the reporter could not make.

The test finds the pocket's two rim edges by their geometry (the
`edges` query: the curved edges of the oval's length that lie in the plane
of the plate's face, not on the pocket's floor), and for each of them:

- previews the fillet (Variable, Radius 0, End Radius 0, a Mid Radius of
  1 mm at Position 0.5) with Tangent Chain off, then adds it: one valid
  solid, the rounding's face there and the rim edge gone, Body2 kept;
- the rounding narrows to the tips: the other rim edge keeps its whole
  length;
- it takes material: more than half and less than twice the volume of a
  rounding whose radius rises evenly to 1 mm and falls back,
  (1 - pi / 4) L / 3 for a rim edge of length L;
- a Mid Radius of 0.8 recomputes, and 1 again gives the same body;
- saved and opened again, the fillet recomputes as saved and after the
  same Mid Radius edits.

Tangent Chain stays off: each rim spline is not one edge in this design.
Sketch2's splines start at corners of its own outline offset 1 mm inward,
tangent to its lines, and the sketch's profile regions take the first
0.0177 mm of each spline, where it stays within 2e-7 mm of the line, as a
stretch along the line (`collapse_overlaps` in core/sketch/src/intersect.rs
keeps the far end of the run of hits as a vertex). So SplitFace1 and the
pocket carry a straight piece 0.0177 mm long at each end of each rim edge,
continuing it tangentially. With Tangent Chain on the fillet's chain takes
those pieces in and the rounding fails on them (the sketch's regions:
mitcad#3888); with it off the rounding stops at
the spline's own ends, where its radius is 0. An End Radius above 0 would
have to end where the spline runs on into such a piece, which a variable
fillet with Tangent Chain off refuses, so the edits change the Mid Radius.

Skipped when the folder or the design is not there.

  python3 fillet-variable-zero-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, feature, find_design, load, run, value

FOLDER = "cloud-1383"
DESIGN = "ff48c4a4"  # the design in the report's archive
ARCHIVE = "17dacead"  # the report's archive
SKIP = "fillet variable zero reported: skipped"

BODY = "F2.b0"
UID = "F20"  # the fillet's uid, past the design's own
FEATURES = ["Sketch1", "Extrude1", "Sketch2", "SplitFace1", "Extrude2", "Sketch3",
            "BoundarySurface1"]
RIM_LENGTH = (33.5, 34.5)  # the oval's edges, some 34 mm
FLAT = 1e-4  # mm: an edge's box this thin along an axis lies in a plane square to it
SECTION = 1.0 - math.pi / 4.0  # a rounding's section per square mm of radius
BODIES = {"query": "bodies", "properties": True}


def size(mid):
    return {"type": "variable", "start": 0, "end": 0,
            "mid": [{"position": 0.5, "radius": mid}]}


def fillet(edge, mid=1):
    """The reported fillet on `edge`, Tangent Chain off."""
    return {"type": "fillet", "body": BODY,
            "sets": [{"edges": [edge], "tangent_chain": False, "size": size(mid)}]}


def items(answer, key):
    """The list of an `edges` query's answer (an object with a filter, the
    list itself without)."""
    return answer.get(key, []) if isinstance(answer, dict) else answer


def volume(case, answer):
    """Body1's volume in a `bodies` query's answer with its properties:
    a solid, beside Body2."""
    bodies = items(answer, "bodies")
    check(isinstance(bodies, list) and len(bodies) == 2,
          f"{case}: {len(bodies) if isinstance(bodies, list) else bodies} bodies, not two")
    found = [b for b in bodies if b.get("uid") == BODY]
    check(len(found) == 1, f"{case}: no body {BODY}")
    check(found[0].get("kind") == "solid", f"{case}: {BODY} is {found[0].get('kind')}, not a solid")
    return float(found[0]["volume"])


def flat_axis(box):
    """The axis along which an edge's box is flat (the edge lies in a plane
    square to it) and the coordinate there, or (None, None)."""
    for axis in range(3):
        if box["max"][axis] - box["min"][axis] < FLAT:
            return axis, 0.5 * (box["max"][axis] + box["min"][axis])
    return None, None


def rim_edges(answer, depth):
    """The pocket's rim edges: the curved edges of the oval's length lying
    in a plane at the body's outside (the plate's face), each with its
    length; the floor's two edges lie `depth` inside."""
    edges = items(answer, "edges")
    boxes = [e["bbox"] for e in edges if e.get("bbox")]
    check(boxes, "the body's edges have no boxes")
    low = [min(b["min"][a] for b in boxes) for a in range(3)]
    high = [max(b["max"][a] for b in boxes) for a in range(3)]
    long = [e for e in edges if e.get("bbox") and e.get("curve") not in ("line", "circle")
            and RIM_LENGTH[0] < float(e["length"]) < RIM_LENGTH[1]]
    rims, floors = [], []
    for e in long:
        axis, at = flat_axis(e["bbox"])
        check(axis is not None, f"the oval's edge {e['name']} lies in no plane square to an axis")
        if min(abs(at - low[axis]), abs(at - high[axis])) < FLAT:
            rims.append((e, axis, at))
        else:
            floors.append((e, axis, at))
    check(len(rims) == 2 and len(floors) == 2,
          f"{len(rims)} rim and {len(floors)} floor edges of the oval, not two each: "
          + ", ".join(f"{e['name']} {e['length']}" for e in long))
    for e, axis, at in floors:
        check(axis == rims[0][1] and abs(abs(at - rims[0][2]) - depth) < 1e-3,
              f"the oval's edge {e['name']} lies {abs(at - rims[0][2])} from the rim, not {depth}")
    return [(e["name"], float(e["length"])) for e, _, _ in rims]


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
    names = [f.get("name") for f in stored.get("features", [])]
    check(names == FEATURES, f"the design's features are {names}")
    check(not any(f.get("type") == "fillet" for f in stored["features"]),
          "the design holds a fillet already")
    check(all(f.get("uid") != UID for f in stored["features"]), f"the design has a feature {UID}")
    pocket = feature(stored, "Extrude2")
    check(pocket.get("operation") == "cut" and "profile_face" in pocket,
          "Extrude2 is not a cut of a body face")
    depth = abs(value(stored, pocket["extent"]["distance"]))

    # The design as saved: the pocket's rim edges, and Body1's volume.
    _, answer = run(options.cli, work, "edges", design,
                    [{"expect": {"feature": "Extrude2", "status": "ok"}},
                     {"expect": {"feature": "BoundarySurface1", "status": "ok", "bodies": 2}}],
                    query={"query": "edges", "body": BODY, "geometry": True})
    rims = rim_edges(answer, depth)
    _, answer = run(options.cli, work, "plain", design, [], query=BODIES)
    plain = volume("plain", answer)
    print(f"ok   Body1 {plain:.4f} mm3, the pocket's rim edges "
          + ", ".join(f"{name} ({length:.4f} mm)" for name, length in rims))

    for i, (edge, length) in enumerate(rims):
        other, other_length = rims[1 - i]
        rounding = f"{UID}:fillet({edge})"
        edits = []
        for mid in (0.8, 1):
            edits.append({"cmd": "edit_feature", "uid": UID, "def": fillet(edge, mid)})
            edits.append({"expect": {"feature": UID, "status": "ok", "bodies": 2, "body": BODY,
                                     "has_face": rounding}})
        steps = [
            {"comment": f"The rim edge {edge}: the fillet previewed, then added (Tangent Chain off)."},
            {"expect": {"body": BODY, "has_edge": edge}},
            {"preview": {"cmd": "add_feature", "def": fillet(edge)}},
            {"cmd": "add_feature", "def": fillet(edge), "uid": UID},
            {"expect": {"feature": UID, "status": "ok", "bodies": 2}},
            {"expect": {"body": BODY, "has_face": rounding, "no_edge": edge, "keep": "rounded"}},
            {"comment": "The rounding narrows to the tips: the other rim edge keeps its whole length."},
            {"expect": {"query": {"query": "measure", "a": {"body": BODY, "edge": other}},
                        "result": {"a": {"length": other_length}}, "tolerance": 1e-5}},
            {"comment": "Mid Radius 0.8, then 1 again: the same body."},
        ] + edits + [{"expect": {"body": BODY, "volume_kept": "rounded", "tolerance": 1e-7}}]
        saved = os.path.join(work, f"rounded-{i}.mitcad")
        _, answer = run(options.cli, work, f"rounded-{i}", design, steps, query=BODIES, save=saved)
        rounded = volume(f"rounded-{i}", answer)
        taken = plain - rounded
        even = SECTION * length / 3.0
        check(0.5 * even < taken < 2.0 * even,
              f"the fillet on {edge} takes {taken} mm3, not between {0.5 * even} and {2.0 * even}")
        print(f"ok   {edge}: the fillet previews, is added and takes {taken:.4f} mm3, "
              "narrows to the tips, recomputes after Mid Radius edits")

        steps = [
            {"comment": "The saved fillet opened again, then Mid Radius 0.8 and 1 again."},
            {"expect": {"feature": UID, "status": "ok", "bodies": 2}},
            {"expect": {"body": BODY, "has_face": rounding, "no_edge": edge,
                        "volume": rounded, "tolerance": 1e-7}},
        ] + edits + [{"expect": {"body": BODY, "volume": rounded, "tolerance": 1e-7}}]
        _, answer = run(options.cli, work, f"reopened-{i}", saved, steps, query=BODIES)
        volume(f"reopened-{i}", answer)
        print(f"ok   {edge}: the saved fillet opened again recomputes as saved and after Mid Radius edits")
    return 0


if __name__ == "__main__":
    sys.exit(main())
