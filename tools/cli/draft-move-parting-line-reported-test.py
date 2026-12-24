# SPDX-License-Identifier: MIT
"""Move Parting Line (mitcad#5972) on the reporter's design of MitCad Cloud
report #2298 (never committed), with the real kernel.

The design lies in `cloud-2298/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id 335cd287, SHA-256 335cd287dfac3faa...), the
design in it by its own content id (9da7ca5b, SHA-256 9da7ca5b0a12a92d...),
copied into the work folder. Its Sketch1 (F1, on XY) draws an 88 x 88 mm
square whose left and right sides are each drawn as two lines 3 degrees
(d7, d8) from the corners at x = +-44, y = +-44 out to x = +-46.306 on the
X axis; Extrude1 (F2) extrudes all its regions 12 mm (d9): a plate whose
outside keeps 88 mm at its ends and grows towards its middle, the shape
the reporter wants a draft to make.

The checks, each by mitcad-cli run on the design:

- the design is the reported one: Sketch1 and Extrude1 as described, the
  points on the X axis at +-(44 + 44 tan 3 deg);
- a plain 88 x 88 x 12 mm plate (Box, a new body, F90) with its sides at
  x = +-44 drafted Symmetric 3 degrees about the XZ plane with Move
  Parting Line (F92) builds one valid body, and it is the plate of the
  hand-drawn Sketch1 extruded again as a new body (F91, Extrude1's
  profiles and distance): the same volume, box and planes of their faces;
- the same draft without the option narrows the plate's ends instead;
- saved, the draft keeps `move_parting_line`; reopened and recomputed it
  gives the same plate, and an edit to Two Sides (3 and 5 degrees) keeps
  the option and makes a step face in the plane (`F92:step`).

Skipped when the folder or the design is not there.

  python3 draft-move-parting-line-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-2298"
ARCHIVE = "335cd287"  # the report's archive
DESIGN = "9da7ca5b"  # the design in it
SKIP = "draft move parting line reported: skipped"

PLATE = "F90"  # the plain square plate added
SKETCHED = "F91"  # the reporter's Sketch1 extruded again as a body
DRAFT = "F92"  # the draft added
HALF = 44.0
HEIGHT = 12.0
ANGLE = math.radians(3.0)
WIDE = HALF + HALF * math.tan(ANGLE)  # at y = 0
SAME = 1e-6  # mm and unit-vector parts: the two plates' geometry
POINT = 1e-6  # mm: the sketch's points


def items_of(answer, key):
    if isinstance(answer, dict):
        return answer.get(key, [])
    return answer if isinstance(answer, list) else []


def body_volume(case, answer, uid):
    found = [b for b in items_of(answer, "bodies") if b.get("uid") == uid]
    check(len(found) == 1, f"{case}: no body {uid} in {str(answer)[:600]}")
    return found[0]["volume"]


def check_valid(case, answer):
    check(isinstance(answer, dict), f"{case}: the check answered {str(answer)[:400]}")
    found = answer.get("bodies", [])
    check(len(found) == 1 and found[0].get("valid") is True,
          f"{case}: the plate is not valid: {found} {str(answer.get('findings'))[:600]}")


def planes(case, faces):
    """The distinct planes of the faces: (unit normal, offset along it),
    each rounded; every face must be planar."""
    found = set()
    for face in faces:
        check(face.get("surface") == "plane", f"{case}: a face is not planar: {face}")
        n = face["normal"]
        length = math.sqrt(sum(v * v for v in n))
        n = [v / length for v in n]
        offset = sum(a * b for a, b in zip(n, face["origin"]))
        found.add(tuple(round(v, 6) + 0.0 for v in n) + (round(offset, 6) + 0.0,))
    return found


def box_of(faces):
    lows = [min(f["bbox"]["min"][i] for f in faces) for i in range(3)]
    highs = [max(f["bbox"]["max"][i] for f in faces) for i in range(3)]
    return lows, highs


def draft_def(sides, extra=None):
    d = {"type": "draft", "body": f"{PLATE}.b0", "faces": sides, "plane": "xz", "angle": "3 deg",
         "symmetric": True, "move_parting_line": True}
    for k, v in (extra or {}).items():
        if v is None:
            d.pop(k, None)
        else:
            d[k] = v
    return d


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = options.cli
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = load(design)
    features = {f.get("uid"): f for f in stored.get("features", [])}
    check(features.get("F1", {}).get("type") == "sketch" and features.get("F2", {}).get("type") == "extrude",
          f"the design's first features are {[(u, f.get('type')) for u, f in list(features.items())[:3]]}")
    for uid in (PLATE, SKETCHED, DRAFT):
        check(uid not in features, f"the design already has a feature {uid}")
    sketch = features["F1"]
    on_axis = sorted(e["at"][0] for e in sketch.get("entities", [])
                     if e.get("type") == "point" and abs(e["at"][1]) < POINT and abs(abs(e["at"][0]) - WIDE) < 1e-3)
    check(len(on_axis) == 2 and all(abs(abs(x) - WIDE) < POINT for x in on_axis),
          f"Sketch1's points on the X axis are {on_axis}, not +-{WIDE}")
    extrude = features["F2"]
    check(all(p.get("sketch") == "F1" for p in extrude.get("profiles", [])) and extrude.get("profiles"),
          f"Extrude1's profiles are {extrude.get('profiles')}")
    print(f"ok   the reported Sketch1: its sides out to +-{WIDE:.6f} on the X axis")

    plate = {"cmd": "add_feature", "uid": PLATE, "def": {
        "type": "box", "plane": "xy", "corner": [-HALF, -HALF], "length": 2 * HALF, "width": 2 * HALF,
        "height": HEIGHT, "operation": "new_body"}}
    sketched = {"cmd": "add_feature", "uid": SKETCHED, "def": {
        "type": "extrude", "profiles": extrude["profiles"], "extent": {"type": "distance", "distance": HEIGHT},
        "operation": "new_body"}}
    faces_of = lambda uid: {"query": "faces", "body": f"{uid}.b0", "geometry": True}  # noqa: E731
    _, answers = run(cli, work, "plates", design, [plate, sketched],
                     query=[faces_of(PLATE), {"query": "feature", "uid": SKETCHED}])
    check(answers[1].get("status") == "ok", f"plates: Sketch1 extruded again is {answers[1]}")
    sides = []
    for face in items_of(answers[0], "faces"):
        n = face.get("normal") or [0, 0, 0]
        if face.get("surface") == "plane" and abs(abs(n[0]) - 1.0) < SAME:
            sides.append(face["names"][0])
    check(len(sides) == 2, f"plates: the plain plate's sides at x = +-44 are {sides}")
    print(f"ok   a plain plate added, its sides {sides}")

    steps = [plate, sketched, {"cmd": "add_feature", "uid": DRAFT, "def": draft_def(sides)}]
    saved = os.path.join(work, "drafted.mitcad")
    queries = [{"query": "feature", "uid": DRAFT},
               {"query": "check_geometry", "bodies": [f"{PLATE}.b0"], "intersections": False},
               {"query": "bodies", "volumes": True}, faces_of(PLATE), faces_of(SKETCHED)]
    _, answers = run(cli, work, "drafted", design, steps, query=queries, save=saved)
    check(answers[0].get("status") == "ok", f"drafted: the draft did not build: {answers[0]}")
    check_valid("drafted", answers[1])
    drafted = body_volume("drafted", answers[2], f"{PLATE}.b0")
    hand = body_volume("drafted", answers[2], f"{SKETCHED}.b0")
    expected = HEIGHT * (4 * HALF * HALF + 2 * HALF * HALF * math.tan(ANGLE))
    check(abs(drafted - expected) <= 1e-8 * expected, f"drafted: the plate is {drafted} mm3, not {expected}")
    check(abs(drafted - hand) <= 1e-8 * hand, f"drafted: the plate is {drafted} mm3, the hand-drawn one {hand}")
    drafted_faces = items_of(answers[3], "faces")
    hand_faces = items_of(answers[4], "faces")
    check(planes("drafted", drafted_faces) == planes("hand-drawn", hand_faces),
          f"drafted: the planes differ:\n  drafted {sorted(planes('drafted', drafted_faces))}\n"
          f"  hand-drawn {sorted(planes('hand-drawn', hand_faces))}")
    low, high = box_of(drafted_faces)
    hand_low, hand_high = box_of(hand_faces)
    check(all(abs(a - b) <= SAME for a, b in zip(low + high, hand_low + hand_high)),
          f"drafted: the box {low} {high}, the hand-drawn plate's {hand_low} {hand_high}")
    check(abs(high[0] - WIDE) <= SAME and abs(low[0] + WIDE) <= SAME,
          f"drafted: the plate reaches x {low[0]} .. {high[0]}, not +-{WIDE}")
    print(f"ok   drafted: one valid plate, {drafted:.6f} mm3, the hand-drawn plate's volume, box and planes")

    # Without the option the ends narrow instead.
    plain = [plate, {"cmd": "add_feature", "uid": DRAFT, "def": draft_def(sides, {"move_parting_line": None})}]
    _, answers = run(cli, work, "plain", design, plain,
                     query=[{"query": "feature", "uid": DRAFT}, {"query": "bodies", "volumes": True}])
    check(answers[0].get("status") == "ok", f"plain: the draft did not build: {answers[0]}")
    narrowed = body_volume("plain", answers[1], f"{PLATE}.b0")
    before = HEIGHT * (4 * HALF * HALF - 2 * HALF * HALF * math.tan(ANGLE))
    check(abs(narrowed - before) <= 1e-8 * before, f"plain: the plate is {narrowed} mm3, not {before}")
    print(f"ok   plain: without the option the ends narrow, {narrowed:.6f} mm3")

    # Saved, reopened, recomputed and edited.
    written = [f for f in load(saved).get("features", []) if f.get("uid") == DRAFT]
    check(len(written) == 1 and written[0].get("move_parting_line") is True and written[0].get("symmetric") is True,
          f"saved: the draft is {written}")
    _, answers = run(cli, work, "reopen", saved, [{"cmd": "recompute", "all": True}],
                     query=[{"query": "feature", "uid": DRAFT}, {"query": "bodies", "volumes": True}])
    check(answers[0].get("status") == "ok", f"reopen: the draft is {answers[0]}")
    again = body_volume("reopen", answers[1], f"{PLATE}.b0")
    check(abs(again - drafted) <= 1e-8 * drafted, f"reopen: the plate is {again} mm3, not {drafted}")
    two = draft_def(sides, {"symmetric": None, "angle2": "5 deg"})
    _, answers = run(cli, work, "edit", saved, [{"cmd": "edit_feature", "uid": DRAFT, "def": two}],
                     query=[{"query": "feature", "uid": DRAFT}, {"query": "bodies", "volumes": True},
                            faces_of(PLATE)])
    check(answers[0].get("status") == "ok", f"edit: the draft is {answers[0]}")
    grown = body_volume("edit", answers[1], f"{PLATE}.b0")
    wanted = HEIGHT * (4 * HALF * HALF + HALF * HALF * (math.tan(ANGLE) + math.tan(math.radians(5.0))))
    check(abs(grown - wanted) <= 1e-8 * wanted, f"edit: the plate is {grown} mm3, not {wanted}")
    stepped = [f for f in items_of(answers[2], "faces")
               if any(n.startswith(f"{DRAFT}:step") for n in f.get("names", []))]
    check(stepped and all(f.get("surface") == "plane" and abs(abs(f["normal"][1]) - 1.0) < SAME
                          and abs(f["origin"][1]) < SAME for f in stepped),
          f"edit: the step faces are {stepped}")
    print(f"ok   saved, reopened and edited to Two Sides: {grown:.6f} mm3, {len(stepped)} step face(s) in the plane")
    return 0


if __name__ == "__main__":
    sys.exit(main())
