# SPDX-License-Identifier: MIT
"""A half-round notch through a pocketed block's wall and its rounding,
repeated on the other walls (MitCad Cloud report #2360, mitcad#6132; the
design never committed), built by the real kernel.

The design is the reporter's, in `cloud-2360/` under MITCAD_MITCAD_REPORTED,
found by its content id or by the id of the report's archive that holds it,
copied into the work folder. A block (Extrude1 to Fillet1: 120 x 120 x 50,
its walls leaning in by 10 degrees, its corners 19.4) with a drafted pocket
(Extrude2 to Fillet3: 70 x 70 at its floor, its corners 10, the floor's
tangent chain rounded with 5), Extrude3 (F12): a cylinder of radius 5, its
axis on the top face, cut from the middle out through the wall at -Y as two
half profiles, and Fillet4 (F13): the notch's two edges on the top rounded
with 1.5.

The floor's chain of roundings closes with a strip 0.002 mm wide on the
pocket's wall at +Y. That strip's short edge starts and ends at one vertex,
whose tolerance is larger than the edge is long, and every cut that split
that wall lost it, and with it the body: "the cut leaves nothing of a body
that the tool does not enclose" (OCCT port patch 6132). The wall at -Y,
which the original cuts, and those at -X and +X have no such edge.

The checks, by two mitcad-cli runs on the design: the first measures the block
and its notch, the second has the rest, each change taken back with `undo`
before the next (reported_designs.run_cases):

- the design as saved: Extrude3 and Fillet4 as they were, one body;
- the report's Circular Pattern of both (four over 360 degrees about Z) with
  Adjust, Identical and Optimized, each in preview and on OK: no warning, one
  body, the block less four of the original's notches with their roundings,
  the copies' notch faces there and their roundings of three times the
  original's area;
- the other features that repeat a cut the same way, each putting one copy
  on the wall at +Y: Mirror about XZ, Rectangular Pattern along Y and
  Pattern on Path along a line, the block less two notches;
- the report's first try, one Extrude through both walls (Extent All, both
  sides), and its upper and lower half profiles alone: the upper one only
  touches the block and is refused as a cut that reaches no body, the lower
  one cuts both notches.

Skipped when the folder or the design is not there.

  python3 pattern-notch-hairline-wall-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import sys

from reported_designs import check, feature, find_design, load, run_cases

FOLDER = "cloud-2360"
DESIGN = "df7954b4"  # the design in the report's archive
ARCHIVE = "b486ff3c"  # the report's archive
SKIP = "pattern notch hairline wall reported: skipped"

BODY = "F2.b0"
CUT = "F12"
ROUNDING = "F13"
BEFORE_THE_NOTCH = 8  # features up to Fillet3
UNDO = {"cmd": "undo"}
COPIES = 4
# From the notch's place on the wall at -Y to its place at +Y: the wall's
# top runs there from 60 - 50 tan 10 deg to 35 + 37 tan 10 deg.
ACROSS = 95.0 - 13.0 * math.tan(math.radians(10.0))
# Of the block's volume: a hundredth of a notch is 4 mm3 of 390 000.
TOLERANCE = 1e-6
AREA_TOLERANCE = 1e-4
# What a cut that reaches no body says (extrude_scope.rs).
TOUCHES_ONLY = "No eligible components intersect the cut"
BODIES = {"query": "bodies", "properties": True}
FACES = {"query": "faces", "body": BODY}


def volume(case, answer):
    """The volume of the one body in a `bodies` query's answer."""
    bodies = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    check(isinstance(bodies, list) and len(bodies) == 1, f"{case}: the bodies are {bodies}, not one")
    check(bodies[0].get("uid") == BODY and bodies[0].get("kind") == "solid",
          f"{case}: the body is {bodies[0].get('uid')}, {bodies[0].get('kind')}")
    return float(bodies[0]["volume"])


def rounding_area(faces, uid):
    """The area of the rounding faces feature `uid` made: rounded there
    (`F14:fillet(...)`: Fillet4's own and the copies' of Adjust and
    Identical) or copied (`F14:inst1(F13:fillet(...))`: Optimized's)."""
    made = re.compile(rf"{uid}:(inst\d+\({ROUNDING}:)?fillet\(")
    return sum(float(face["area"]) for face in faces
               if any(made.match(name) for name in face.get("names", [])))


def built(uid, expected):
    """Expectations of a repeat `uid`: made without a warning, one body of
    the volume `expected`."""
    return [{"expect": {"bodies": 1}},
            {"expect": {"feature": uid, "status": "ok",
                        "explain": [{"query": "feature", "uid": uid}]}},
            {"expect": {"query": {"query": "feature", "uid": uid},
                        "result": {"status": "ok", "level": None}}},
            {"expect": {"body": BODY, "volume": expected, "tolerance": TOLERANCE}}]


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
    uids = {f.get("name"): f.get("uid") for f in stored["features"]}
    check(uids.get("Extrude3") == CUT and uids.get("Fillet4") == ROUNDING and len(uids) == 11,
          f"the design's features are {uids}")
    profiles = feature(stored, "Extrude3")["profiles"]
    check(len(profiles) == 2, f"Extrude3 has {len(profiles)} profiles, not the two halves")
    objects = {"type": "features", "features": [CUT, ROUNDING]}

    # The block without the notch, with it, and with its rounding.
    def measured(position):
        return [{"cmd": "set_marker", "position": position}, {"expect": {"bodies": 1}}, {"query": BODIES}, UNDO]

    ((bodies, faces), (without,), (sharp,)) = run_cases(options.cli, work, "as-saved", design, [
        ("saved", [{"expect": {"feature": CUT, "status": "ok"}},
                   {"expect": {"feature": ROUNDING, "status": "ok", "bodies": 1}},
                   {"query": BODIES}, {"query": FACES}]),
        ("plain", measured(BEFORE_THE_NOTCH)),
        ("cut", measured(10))])
    plain = volume("plain", without)
    cut = plain - volume("cut", sharp)
    notch = plain - volume("saved", bodies)
    area = rounding_area(faces, ROUNDING)
    check(350.0 < cut < notch < 500.0, f"the notch takes {cut:.4f} mm3, with its rounding {notch:.4f}")
    check(area > 0.0, "Fillet4 has no face")
    print(f"ok   as saved: the block {plain:.3f} mm3, a notch {cut:.4f}, with its rounding {notch:.4f}")

    # The report's pattern.
    cases = []
    computes = ("adjust", "identical", "optimized")
    for compute in computes:
        # (A preview takes no uid: the feature is not made yet.)
        shown = {"cmd": "add_feature", "def": {
            "type": "circular_pattern", "objects": objects, "axis": {"type": "origin", "axis": "z"},
            "quantity": COPIES, "angle": 2.0 * math.pi, "symmetric": False, "compute": compute}}
        steps = [{"preview": shown}, dict(shown, uid="F14")] + built("F14", plain - COPIES * notch)
        steps += [{"expect": {"body": BODY, "has_face": f"F14:inst{n}({CUT}:side(c1[c6,c6]#0))"}}
                  for n in range(1, COPIES)]
        cases.append((compute, steps + [{"query": FACES}, UNDO]))

    # The other repeats, one copy on the wall at +Y.
    line = {"cmd": "add_feature", "uid": "F14", "def": {"type": "sketch", "plane": "xy", "entities": [
        {"id": "p1", "type": "point", "at": [0, -10], "fixed": True},
        {"id": "p2", "type": "point", "at": [0, 10], "fixed": True},
        {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}}
    steps = [line]
    repeats = (
        ("Mirror", {"type": "mirror", "objects": objects, "plane": "xz", "compute": "adjust"}),
        ("Rectangular Pattern", {
            "type": "rectangular_pattern", "objects": objects,
            "direction1": {"axis": {"type": "origin", "axis": "y"}, "quantity": 2, "distance": ACROSS},
            "distance_type": "spacing", "compute": "adjust"}),
        ("Pattern on Path", {
            "type": "path_pattern", "objects": objects, "path": {"sketch": "F14", "curve": "c3"},
            "quantity": 2, "distance": ACROSS, "distance_type": "spacing", "start": 0, "flip": False,
            "along_path": False, "symmetric": False, "compute": "adjust"}))
    for k, (name, definition) in enumerate(repeats):
        uid = f"F{15 + k}"
        steps += [{"comment": name}, {"cmd": "add_feature", "uid": uid, "def": definition}]
        steps += built(uid, plain - 2 * notch)
        steps += [UNDO]
    cases.append(("repeats", steps + [UNDO]))

    # The report's first try: the profiles through both walls.
    extrude = {k: v for k, v in feature(stored, "Extrude3").items()
               if k not in ("uid", "name", "component", "visible", "suppressed")}
    extrude["extent"] = {"type": "through_all", "both_sides": True}
    steps = [{"cmd": "delete_feature", "uid": ROUNDING},
             {"cmd": "edit_feature", "uid": CUT, "def": extrude}]
    steps += built(CUT, plain - 2 * cut)
    cases.append(("through", steps + [UNDO, UNDO]))
    halves = [f"half-{half}" for half in range(len(profiles))]
    for case, profile in zip(halves, profiles):
        cases.append((case, [{"cmd": "delete_feature", "uid": ROUNDING},
                             {"cmd": "edit_feature", "uid": CUT, "def": dict(extrude, profiles=[profile])},
                             {"query": BODIES}, {"query": {"query": "feature", "uid": CUT}}, UNDO, UNDO]))

    found = run_cases(options.cli, work, "repeated", design, cases)
    answers = {case: given for (case, _), given in zip(cases, found)}
    for compute in computes:
        faces = answers[compute][-1]
        original, copies = rounding_area(faces, ROUNDING), rounding_area(faces, "F14")
        check(abs(original - area) <= AREA_TOLERANCE * area,
              f"{compute}: the original's rounding has {original:.5f} mm2, {area:.5f} before the pattern")
        check(abs(copies - (COPIES - 1) * area) <= AREA_TOLERANCE * copies,
              f"{compute}: the copies' roundings have {copies:.5f} mm2, not {COPIES - 1} x {area:.5f}")
        print(f"ok   {compute}: four notches with their roundings, one body, in preview and on OK")
    print(f"ok   {', '.join(name for name, _ in repeats)}: a second notch on the opposite wall")
    # Which of the two profiles is the upper half is the sketch's: the one
    # that only touches the block's top is refused in the words for that, and
    # not with a failure of the kernel's.
    touching = 0
    for case in halves:
        bodies, state = answers[case]
        taken = plain - volume(case, bodies)
        if state.get("status") == "ok":
            check(abs(taken - 2 * cut) <= TOLERANCE * plain, f"{case} takes {taken:.4f} mm3, not {2 * cut:.4f}")
        else:
            touching += 1
            check(TOUCHES_ONLY in json.dumps(state), f"{case}: {state}")
            check(abs(taken) <= TOLERANCE * plain, f"{case} takes {taken:.4f} mm3, not nothing")
    check(touching == 1, f"{touching} of the two half profiles only touch the block, not one")
    print("ok   one Extrude through both walls, and its half profiles alone")
    return 0


if __name__ == "__main__":
    sys.exit(main())
