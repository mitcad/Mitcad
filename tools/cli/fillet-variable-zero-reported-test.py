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
of the plate's face, not on the pocket's floor). Each rim and floor edge is
a spline whole (33.965 mm), and Body1 has no edge shorter than 0.1 mm
(mitcad#3888: Sketch2's splines start at corners of its own outline offset
1 mm inward, tangent to its lines; the sketch's profile regions cut each
spline 0.0177 mm from such a corner, where it is still within 2e-7 mm of
the line, and SplitFace1 and the pocket carried a straight piece of
0.0177 mm at each end of each rim edge). For each rim edge, with Tangent
Chain off and then on (the default):

- previews the fillet (Variable, Radius 0, End Radius 0, a Mid Radius of
  1 mm at Position 0.5), then adds it: one valid solid, the rounding's
  face there and the rim edge gone, Body2 kept;
- the rounding narrows to the tips: the other rim edge keeps its whole
  length;
- it takes material: more than half and less than twice the volume of a
  rounding whose radius rises evenly to 1 mm and falls back,
  (1 - pi / 4) L / 3 for a rim edge of length L; with Tangent Chain on the
  chain takes in no other edge (the tips are sharp): the same volume as
  with it off;
- a Mid Radius of 0.8 recomputes, and 1 again; with Tangent Chain on, an
  End Radius of 0.5 is refused in words, and 0 again gives the same body;
- saved and opened again, the fillet recomputes as saved and after the
  same Mid Radius edits.

An End Radius above 0 cannot be built on this design: SplitFace1 splits
the plate's face along Sketch2's regions, and the piece beside each rim
edge lies between the spline and the outline's line it leaves
tangentially, so it narrows to no width at the oval's tips. A rounding of
0.5 mm there is wider than that piece and would take it away, and it
cannot meet the faces beyond it; the fillet says so in words (`is wider
than face`). Each edit's status is checked before its faces, so that a
failing edit says why. With Tangent Chain off the same edit fails as well
(a bundle check saw no rounding face after it); its words are checked
with the chain on only.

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
SPLINE = (33.96, 33.97)  # a spline of Sketch2 whole, 33.965 mm (33.9296 when cut)
SHORT = 0.1  # mm: no edge of Body1 this short (the cut left 0.0177 mm pieces)
FLAT = 1e-4  # mm: an edge's box this thin along an axis lies in a plane square to it
SECTION = 1.0 - math.pi / 4.0  # a rounding's section per square mm of radius
END = 0.5  # the End Radius edit, refused: the face beside the rim narrows to the tip
WIDER = "is wider than face"  # the refusal's words
BODIES = {"query": "bodies", "properties": True}


def size(mid, end):
    return {"type": "variable", "start": 0, "end": end,
            "mid": [{"position": 0.5, "radius": mid}]}


def fillet(edge, chain, mid=1, end=0):
    """The reported fillet on `edge`, Tangent Chain `chain`."""
    return {"type": "fillet", "body": BODY,
            "sets": [{"edges": [edge], "tangent_chain": chain, "size": size(mid, end)}]}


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
    length; the floor's two edges lie `depth` inside. Each is a spline of
    Sketch2 whole, and no edge of the body is short (mitcad#3888)."""
    edges = items(answer, "edges")
    short = [e for e in edges if float(e.get("length", SHORT)) < SHORT]
    check(not short, "the body has short edges (a spline of Sketch2 cut near its ends): "
          + ", ".join(f"{e['name']} {e['length']}" for e in short))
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
        check(SPLINE[0] < float(e["length"]) < SPLINE[1],
              f"the oval's edge {e['name']} is {e['length']} mm long, not a spline of Sketch2 whole")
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
          + ", ".join(f"{name} ({length:.4f} mm)" for name, length in rims)
          + ", each a spline whole, no short edges")

    for i, (edge, length) in enumerate(rims):
        other, other_length = rims[1 - i]
        rounding = f"{UID}:fillet({edge})"
        volumes = {}
        for chain in (False, True):
            case = f"{'on' if chain else 'off'}-{i}"
            words = f"Tangent Chain {'on' if chain else 'off'}"

            def edit(mid=1, chain=chain):
                # The status first, so that a failing edit says why.
                return [{"cmd": "edit_feature", "uid": UID, "def": fillet(edge, chain, mid)},
                        {"expect": {"feature": UID, "status": "ok"}},
                        {"expect": {"bodies": 2, "body": BODY, "has_face": rounding}}]

            # An End Radius above 0: wider than the face beside the rim at
            # the tip, refused in words.
            refused = [{"cmd": "edit_feature", "uid": UID, "def": fillet(edge, chain, 1, END)},
                       {"expect": {"feature": UID, "status": "error", "error_contains": WIDER}}]

            steps = [
                {"comment": f"The rim edge {edge}: the fillet previewed, then added ({words})."},
                {"expect": {"body": BODY, "has_edge": edge}},
                {"preview": {"cmd": "add_feature", "def": fillet(edge, chain)}},
                {"cmd": "add_feature", "def": fillet(edge, chain), "uid": UID},
                {"expect": {"feature": UID, "status": "ok", "bodies": 2}},
                {"expect": {"body": BODY, "has_face": rounding, "no_edge": edge, "keep": "rounded"}},
                {"comment": "The rounding narrows to the tips: the other rim edge keeps its whole length."},
                {"expect": {"query": {"query": "measure", "a": {"body": BODY, "edge": other}},
                            "result": {"a": {"length": other_length}}, "tolerance": 1e-5}},
                {"comment": "Mid Radius 0.8, then 1 again"
                            + (f"; End Radius {END} refused in words, then 0 again" if chain else "")
                            + ": the same body."},
            ] + edit(0.8) + edit(1) + (refused + edit(1) if chain else []) + [
                {"expect": {"body": BODY, "volume_kept": "rounded", "tolerance": 1e-7}}]
            saved = os.path.join(work, f"rounded-{case}.mitcad")
            _, answer = run(options.cli, work, f"rounded-{case}", design, steps, query=BODIES,
                            save=saved)
            rounded = volume(f"rounded-{case}", answer)
            taken = plain - rounded
            even = SECTION * length / 3.0
            check(0.5 * even < taken < 2.0 * even,
                  f"the fillet on {edge} ({words}) takes {taken} mm3, "
                  f"not between {0.5 * even} and {2.0 * even}")
            volumes[chain] = rounded
            if chain:
                check(abs(rounded - volumes[False]) <= 1e-4,
                      f"the fillet on {edge} takes {plain - rounded} mm3 with Tangent Chain on and "
                      f"{plain - volumes[False]} mm3 with it off: the chain took in other edges")
            print(f"ok   {edge} ({words}): the fillet previews, is added and takes {taken:.4f} mm3, "
                  "narrows to the tips, recomputes after Mid Radius"
                  + (f" edits, refuses End Radius {END} in words and recomputes after it"
                     if chain else " edits"))

            steps = [
                {"comment": "The saved fillet opened again, Mid Radius 0.8 and 1 again."},
                {"expect": {"feature": UID, "status": "ok", "bodies": 2}},
                {"expect": {"body": BODY, "has_face": rounding, "no_edge": edge,
                            "volume": rounded, "tolerance": 1e-7}},
            ] + edit(0.8) + edit(1) + [
                {"expect": {"body": BODY, "volume": rounded, "tolerance": 1e-7}}]
            _, answer = run(options.cli, work, f"reopened-{case}", saved, steps, query=BODIES)
            check(abs(volume(f"reopened-{case}", answer) - rounded) <= 1e-7 * abs(rounded),
                  f"the fillet on {edge} ({words}) opened again takes another volume")
            print(f"ok   {edge} ({words}): the saved fillet opened again recomputes as saved and "
                  "after Mid Radius edits")
    return 0


if __name__ == "__main__":
    sys.exit(main())
