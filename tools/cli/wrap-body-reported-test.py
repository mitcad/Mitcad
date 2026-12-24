# SPDX-License-Identifier: MIT
"""Wrap Body on the reporter's tile of MitCad Cloud report 1945
(mitcad#5024; never committed), built by the real kernel.

The design is in the report's zip in `cloud-1945/` under
MITCAD_MITCAD_REPORTED, found by the zip's content id and copied into the
work folder. Its Body9 (F24.b0) is a flat panel 10 mm thick of hexagonal
cells with a leaf-shaped relief (a loft mirrored and combined into each
cell, patterned round one cell's edge). The reporter wants it bent round a
central axis and repeated with Circular Pattern into a ring.

The test reads the panel's faces as the design builds them and places the
wrap as the report asks:

- the neutral face: the panel's largest planar face on the outside of its
  box (its flat back), square to one model axis (k);
- across the axis (a): the in-plane model axis along which the panel ends in
  flat faces at both sides of its box, so that the copies of a ring meet
  face to face; along the axis (b): the third model axis;
- the axis: along b, over the middle of the panel's width W across it, at
  R = 6 W / (2 pi) outside the back, so that the panel wraps through 60
  degrees and 6 copies close a full turn.

The checks, each by mitcad-cli run on the design:

- Wrap Body: ok, the panel one solid with as many faces as before and every
  face name it had (the leaf relief kept on the bent tile), its extent along
  the axis unchanged;
- Circular Pattern of it 6 times over 360 degrees about the same axis as
  new bodies: each copy as large as the wrapped panel, the two copies next
  to the panel touching it (within 1e-4 mm: the copies meet at the seams),
  the others apart from it;
- the same pattern joined (the reporter's flow): one solid ring of six
  panels' volume (within a relative 1e-5), the design's other bodies as
  they were.

The five distances, each between two whole bodies of 440 faces as a person
measures them, took 133 s of the test's 160 s (mitcad#6055): 22 .. 27 s each,
the copy opposite the panel, 232 mm away, as long as those that touch it.
OCCT's extrema classified every vertex of each body in the other's solid;
now only the vertices in the other's box are (analysis::min_distance,
geometry/analysis/src/measure.cpp). Each distance's time is printed.

Skipped when the folder or the design is not there.

  python3 wrap-body-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys
import time

from reported_designs import check, fail, find_design, load, run

FOLDER = "cloud-1945"
ARCHIVE = "39989fe6"  # the report's zip
SKIP = "wrap body reported: skipped"

BODY = "F24.b0"  # Body9
COPIES = 6
TOLERANCE = 1e-5  # relative, of volumes
SEAM = 1e-4  # mm: copies that meet at a seam
SQUARE = 1e-9  # a normal along a model axis
FLAT = 1e-6  # mm: a face on the side of the box

BODIES = {"query": "bodies", "properties": True}


def body_of(answer, uid):
    bodies = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    found = [b for b in bodies if b.get("uid") == uid]
    check(len(found) == 1, f"{len(found)} bodies {uid} in the answer")
    return found[0]


def axis_of(normal):
    """The model axis a unit normal lies along, or None."""
    k = max(range(3), key=lambda i: abs(normal[i]))
    return k if abs(normal[k]) > 1.0 - SQUARE else None


def plane_faces(faces, k, level, sign):
    """The planar faces square to axis k at `level` whose outward normal
    points along `sign` on k."""
    found = []
    for f in faces:
        if f.get("surface") != "plane" or "normal" not in f or not f.get("names"):
            continue
        n = f["normal"]
        if axis_of(n) != k or n[k] * sign <= 0.0:
            continue
        if abs(f["origin"][k] - level) <= FLAT:
            found.append(f)
    return found


def print_measure_times(work, began, count):
    """When each distance of the run "seams" was answered (seconds from its
    start, its answer's file written then), so that a slow one shows."""
    answers = [os.path.join(work, f"seams-query{i or ''}-answer.json") for i in range(count)]
    print("  the distances answered at "
          + ", ".join(f"{os.path.getmtime(path) - began:.1f}" for path in answers if os.path.exists(path)) + " s")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(ARCHIVE,))
    if design is None:
        return 0
    stored = load(design)
    names = [f.get("name") for f in stored.get("features", [])]
    check("CircularPattern1" in names and "Mirror4" in names, f"the design's features are {names}")
    check(not any(f.get("type") == "wrap_body" for f in stored["features"]),
          "the design holds a wrap already")
    check(any(b.get("uid") == BODY for b in stored.get("bodies", [])), f"the design has no body {BODY}")

    # The panel as the design builds it.
    _, (faces, bodies) = run(options.cli, work, "panel", design,
                             [{"expect": {"feature": "CircularPattern1", "status": "ok"}}],
                             query=[{"query": "faces", "body": BODY, "geometry": True}, BODIES])
    panel = body_of(bodies, BODY)
    check(panel.get("kind") == "solid", f"Body9 is {panel.get('kind')}, not a solid")
    low, high = panel["bbox"]["min"], panel["bbox"]["max"]
    face_names = sorted(n for f in faces for n in f.get("names", []))
    check(len(faces) == panel["faces"], f"{len(faces)} faces listed of {panel['faces']}")

    # The neutral face: the largest planar face on the outside of the box.
    planar = [f for f in faces if f.get("surface") == "plane" and "normal" in f and f.get("names")]
    check(planar, "the panel has no planar face")
    k = axis_of(max(planar, key=lambda f: f["area"])["normal"])
    check(k is not None, "the panel's largest planar face is not square to a model axis")
    backs = plane_faces(faces, k, high[k], 1.0) + plane_faces(faces, k, low[k], -1.0)
    check(backs, "the panel has no planar face on the outside of its box")
    back = max(backs, key=lambda f: f["area"])
    sign = 1.0 if back["normal"][k] > 0.0 else -1.0
    level = back["origin"][k]

    # Across the axis: an in-plane axis along which the panel ends in flat
    # faces at both sides.
    ends = []
    for a in (i for i in range(3) if i != k):
        if plane_faces(faces, a, high[a], 1.0) and plane_faces(faces, a, low[a], -1.0):
            ends.append(a)
    check(ends, "the panel ends in flat faces along neither model axis in its plane")
    a = max(ends, key=lambda i: high[i] - low[i])
    b = 3 - k - a
    width = high[a] - low[a]
    radius = COPIES * width / (2.0 * math.pi)
    origin = [0.0, 0.0, 0.0]
    origin[k] = level + sign * radius
    origin[a] = (low[a] + high[a]) / 2.0
    origin[b] = (low[b] + high[b]) / 2.0
    direction = [0.0, 0.0, 0.0]
    direction[b] = 1.0
    axis = {"origin": origin, "direction": direction}
    print(f"ok   the panel: {len(faces)} faces, {panel['volume']:.3f} mm3; its back {back['names'][0]} "
          f"({back['area']:.1f} mm2), {width:.3f} mm across axis {'xyz'[a]}: the axis along {'xyz'[b]} "
          f"at R = {radius:.4f} mm")

    wrap = {"cmd": "add_feature", "def": {"type": "wrap_body", "bodies": [BODY],
                                         "neutral": {"body": BODY, "face": back["names"][0]},
                                         "axis": axis}}
    wrapped_steps = [wrap,
                     {"expect": {"feature": "WrapBody1", "status": "ok", "body": BODY,
                                 "faces": panel["faces"]}}]
    wrapped_steps += [{"expect": {"body": BODY, "has_face": n}} for n in sorted(set(face_names))]

    def pattern(combine):
        return {"cmd": "add_feature", "def": {
            "type": "circular_pattern", "objects": {"type": "bodies", "bodies": [BODY]}, "axis": axis,
            "quantity": COPIES, "angle": 2.0 * math.pi, "combine": combine}}

    patterned = [{"expect": {"feature": "CircularPattern2", "status": "ok"}}]

    # Wrapped, and patterned as new bodies.
    _, (after, wrapped_faces) = run(options.cli, work, "copies", design,
                                    wrapped_steps + [pattern(False)] + patterned,
                                    query=[BODIES, {"query": "faces", "body": BODY}])
    wrapped = body_of(after, BODY)
    check(wrapped.get("kind") == "solid", f"the wrapped panel is {wrapped.get('kind')}, not a solid")
    check(sorted(n for f in wrapped_faces for n in f.get("names", [])) == face_names,
          "the wrapped panel's face names differ from the flat panel's")
    along = (wrapped["bbox"]["max"][b] - wrapped["bbox"]["min"][b]) - (high[b] - low[b])
    check(abs(along) <= 1e-4, f"the panel's length along the axis changed by {along} mm")
    volume = float(wrapped["volume"])
    known = {x.get("uid") for x in bodies}
    copies = [x for x in after if x.get("uid") not in known]
    check(len(copies) == COPIES - 1, f"{len(copies)} copies, not {COPIES - 1}")
    for c in copies:
        check(abs(float(c["volume"]) - volume) <= TOLERANCE * volume,
              f"copy {c['uid']}: {c['volume']} mm3, the panel {volume} mm3")
    print(f"ok   wrapped: {volume:.3f} mm3, every face kept; {len(copies)} copies as large")

    # The copies next to the panel meet it at its ends.
    measures = [{"query": "measure", "a": {"body": BODY}, "b": {"body": c["uid"]}} for c in copies]
    began = time.time()
    _, answers = run(options.cli, work, "seams", design, wrapped_steps + [pattern(False)] + patterned,
                     query=measures)
    print_measure_times(work, began, len(measures))
    distances = sorted(float(m["between"]["distance"]) for m in answers)
    check(distances[0] <= SEAM and distances[1] <= SEAM,
          f"the copies next to the panel are {distances[:2]} mm from it, not touching")
    check(distances[2] > 10 * SEAM, f"a third copy touches the panel: {distances}")
    print(f"ok   the two copies next to the panel meet it ({distances[0]:.2e}, {distances[1]:.2e} mm)")

    # Joined, as the reporter means to: one solid ring.
    _, ring_bodies = run(options.cli, work, "ring", design, wrapped_steps + [pattern(True)] + patterned,
                         query=BODIES)
    ring = body_of(ring_bodies, BODY)
    check(ring.get("kind") == "solid", f"the ring is {ring.get('kind')}, not a solid")
    check(len(ring_bodies) == len(bodies), f"{len(ring_bodies)} bodies after the joined pattern, "
                                           f"{len(bodies)} before")
    expected = COPIES * volume
    check(abs(float(ring["volume"]) - expected) <= TOLERANCE * expected,
          f"the ring is {ring['volume']} mm3, six panels {expected} mm3")
    print(f"ok   the ring: one solid of {float(ring['volume']):.3f} mm3, six wrapped panels")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyError as missing:
        fail(f"an answer lacks {missing}")
