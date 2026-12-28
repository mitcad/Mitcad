# SPDX-License-Identifier: MIT
# check-all sources: core/model-cam/src/document/cam/holes.rs core/model-cam/src/document/cam/holes core/model/src/document/cosmetic_threads.rs core/model/src/document/threaded_bores.rs core/model/src/features/hole.rs
"""The holes CAM finds where threads took their drilled walls, on the geometry
kernel (mitcad#7246).

A plate 20 thick (F1) and one 8 thick (F5), their tops level, each with two
1/2-14 NPT through holes with Tapered, one modelled and one cosmetic: the
taper ends in the thick plate and takes the whole wall in the thin one. The
thick plate also has an M6x1 hole 8 deep whose modelled thread, with a radial
clearance, takes the whole wall. A pattern (F8) and a mirror (F9) copy both
plates. A third plate (F10) has three such M6 holes, and later features cut a
counterbore, a countersink and a lower face over them.

One `mitcad-cli run` makes them, asks for the holes and generates a Drill that
picks the cosmetic hole of the thick plate, with Same Thread and Only Same
Hole Depth, and adds a Drill picked on the wall under the counterbore.
Checked: every hole goes from its start to its bottom, in one step at its
drilled diameter, open and whole; those under the later cuts start where these
end; the first Drill takes the six NPT holes through the thick plate and its
copies.

  python3 cam-threaded-bores-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(90)
NEAR = 2e-3  # mm

NPT_DRILL = 17.4734
M6_BORE = 4.9175  # its basic minor diameter
MODELLED, COSMETIC, M6 = [25.0, 20.0], [60.0, 20.0], [90.0, 20.0]
THIN_MODELLED, THIN_COSMETIC = [25.0, 70.0], [60.0, 70.0]
BORED, SUNK, LOWERED = [15.0, 240.0], [45.0, 240.0], [80.0, 240.0]
# The 90 degree cone cut over SUNK: 4 mm wide at Z 17.5, 9 mm at the top.
SUNK_TOP = -(2.5 - (M6_BORE / 2 - 2))


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def near(value, wanted):
    return value is not None and abs(value - wanted) < NEAR


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def level(z):
    return {"origin": [0, 0, z], "normal": [0, 0, 1]}


def box(corner, size, z, height, operation="new_body"):
    return add({"type": "box", "plane": level(z), "corner": corner, "length": size[0],
                "width": size[1], "height": height, "operation": operation})


def hole(plate, points, diameter, extent, thread):
    return add({
        "type": "hole", "participants": [f"{plate}.b0"],
        "placement": {"type": "face", "body": f"{plate}.b0", "face": f"{plate}:top",
                      "points": [[x, y, 20] for x, y in points]},
        "diameter": diameter, "extent": extent, "thread": thread})


def npt(plate, point, modelled):
    return hole(plate, [point], NPT_DRILL, {"type": "through_all"},
                {"standard": "npt", "designation": "1/2-14 NPT", "taper": True,
                 "modeled": modelled})


def m6(plate, points):
    return hole(plate, points, 5, {"type": "distance", "depth": 8},
                {"designation": "M6x1", "class": "6H", "modeled": True, "radial_clearance": 0.1})


def ok(feature, **more):
    return {"expect": {"feature": feature, "status": "ok", **more}}


PLATES = {"type": "bodies", "bodies": ["F1.b0", "F5.b0"]}
MACHINE = {
    "id": "mill",
    "machine": {
        "name": "Mill", "controller": "linuxcnc",
        "travel": {"min": [0, 0, -300], "max": [600, 400, 0]},
        "spindle": {"min_rpm": 100, "max_rpm": 12000, "spin_up_seconds": 1, "nose_diameter": 50,
                    "nose_length": 80},
        "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}},
    "tools": {"tools": [{
        "number": 1, "name": "17.5 mm drill", "shape": {"kind": "drill", "point_angle": 118},
        "diameter": 17.5, "flute_length": 60, "length": 90,
        "cutting": {"spindle_rpm": 1500, "feed": 200, "plunge_feed": 200}}, {
        "number": 2, "name": "5 mm drill", "shape": {"kind": "drill", "point_angle": 118},
        "diameter": 5, "flute_length": 40, "length": 70,
        "cutting": {"spindle_rpm": 1500, "feed": 200, "plunge_feed": 200}}]},
}
DRILL = {"name": "Drill", "kind": {"type": "drill", "holes": {"mode": "same_thread",
                                                              "same_depth": True}},
         "tool": 1, "depths": {"bottom": -20},
         "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F3:hole0.wall"}}]}
# On the wall under the counterbore, which is no face of the plate.
UNDER = {"name": "Under", "kind": {"type": "drill"}, "tool": 2, "depths": {"bottom": -8},
         "inputs": [{"kind": "point", "at": {"body": "F10.b0", "face": "F11:hole0.wall"}}]}

STEPS = [
    box([0, 0], [110, 40], 0, 20),
    npt("F1", MODELLED, True),
    npt("F1", COSMETIC, False),
    m6("F1", [M6]),
    box([0, 50], [110, 40], 12, 8),
    npt("F5", THIN_MODELLED, True),
    npt("F5", THIN_COSMETIC, False),
    add({"type": "rectangular_pattern", "objects": PLATES, "distance_type": "spacing",
         "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 2, "distance": 130}}),
    add({"type": "mirror", "objects": PLATES,
         "plane": {"origin": [0, 100, 0], "normal": [0, 1, 0]}}),
    box([0, 220], [110, 40], 0, 20),
    m6("F10", [BORED, SUNK, LOWERED]),
    add({"type": "cylinder", "plane": level(18), "center": BORED, "diameter": 9, "height": 2,
         "operation": "cut"}),
    add({"type": "cone", "plane": level(17.5), "center": SUNK, "radius": 2, "top_radius": 4.5,
         "height": 2.5, "operation": "cut"}),
    box([70, 230], [20, 20], 18, 2, "cut"),
    # The tapers end in the thick plate and leave a piece of its walls.
    ok("F2", body="F1.b0", has_face="F2:hole0.wall"),
    ok("F3", body="F1.b0", has_face="F3:hole0.wall"),
    *[ok(f"F{k}") for k in range(4, 15)],
    {"cmd": "cam_machine_put", "machine": MACHINE},
    {"cmd": "cam_setup_add", "setup": {"machine": "mill"}},
    {"cmd": "cam_operation_add", "setup": 1, "operation": DRILL},
    {"cmd": "cam_generate", "setup": 1},
    {"query": {"query": "cam_operations", "setup": 1}},
    # Setups and operations are numbered together: the setup is 1, the Drill 2.
    {"query": {"query": "cam_holes", "setup": 1, "operation": 2}},
    {"cmd": "cam_operation_add", "setup": 1, "operation": UNDER},
]


def run(cli, folder, steps):
    """The steps' answers, one a step. Each step's time goes to a file, which
    a failure prints the end of."""
    with open(os.path.join(folder, "holes.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    told = os.path.join(folder, "steps.txt")
    with open(told, "w", encoding="utf-8") as f:
        try:
            ended = subprocess.run([cli, "run", "holes.json", "--answers", "answers.json"],
                                   cwd=folder, stdout=f, stderr=f, timeout=TIMEOUT, check=False,
                                   env={**os.environ, "MITCAD_LOG_TIMING": "1"}).returncode
        except subprocess.TimeoutExpired:
            ended = f"not ended in {TIMEOUT} s"
    with open(told, encoding="utf-8", errors="replace") as f:
        last = "".join(f.readlines()[-80:])
    check(ended == 0, f"run ({ended}):\n{last}")
    with open(os.path.join(folder, "answers.json"), encoding="utf-8") as f:
        answers = json.load(f)
    print(f"ok   {len(steps)} steps")
    return [json.loads(a) if isinstance(a, str) else a for a in answers]


def at(found, place):
    """The one hole or boss of an answer at a place."""
    there = [h for h in found["holes"]
             if near(h["center"][0], place[0]) and near(h["center"][1], place[1])]
    check(len(there) == 1, f"at {place}: {there}")
    return there[0]


def step(found, place, top, bottom, diameter):
    """The hole at a place, whose lowest step is checked; its steps' number."""
    h = at(found, place)
    last = h["steps"][-1]
    check(h["kind"] == "hole" and h["open"] is True and h["partial"] is False,
          f"not an open, whole hole: {h}")
    check(near(last["top"], top) and near(last["bottom"], bottom),
          f"not from {top} to {bottom}: {h}")
    check(near(last["diameter"], diameter), f"not {diameter} wide: {h}")
    print(f"ok   hole at {place}: {last['top']} to {last['bottom']}")
    return h, len(h["steps"])


def placed():
    """Where the plates are: as made, patterned and mirrored."""
    return [("made", lambda p: p),
            ("patterned", lambda p: [p[0] + 130, p[1]]),
            ("mirrored", lambda p: [p[0], 200 - p[1]])]


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    folder = os.path.abspath(options.work)
    os.makedirs(folder, exist_ok=True)
    operations, found = run(os.path.abspath(options.cli), folder, STEPS)[-3:-1]
    # All that was found, so that one failure shows the rest too.
    for h in found["holes"]:
        print(f"     {json.dumps(h)}")
    print(f"     drilled: {json.dumps(found['drilled'])}")
    print(f"     operations: {json.dumps(operations['operations'])}")

    thick = []
    for name, move in placed():
        print(f"     {name}:")
        for place, bottom, diameter in [
                (MODELLED, -20, NPT_DRILL), (COSMETIC, -20, NPT_DRILL), (M6, -8, M6_BORE),
                (THIN_MODELLED, -8, NPT_DRILL), (THIN_COSMETIC, -8, NPT_DRILL)]:
            h, steps = step(found, move(place), 0, bottom, diameter)
            check(steps == 1 and h["countersink"] is False, f"not one plain step: {h}")
            check((h["end"] == "through") == (place != M6), f"its end: {h}")
            if bottom == -20:
                thick.append(move(place))
    print("     under later cuts:")
    h, steps = step(found, BORED, -2, -8, M6_BORE)
    check(steps == 2 and near(h["steps"][0]["diameter"], 9) and near(h["top"], 0),
          f"no counterbore over it: {h}")
    h, steps = step(found, SUNK, SUNK_TOP, -8, M6_BORE)
    check(steps == 1 and h["countersink"] is True, f"not countersunk: {h}")
    h, steps = step(found, LOWERED, -2, -8, M6_BORE)
    check(steps == 1 and h["countersink"] is False, f"not one plain step: {h}")
    check(len(found["holes"]) == 18, f"{len(found['holes'])} holes and bosses, not 18")

    states = [o["state"] for o in operations["operations"]]
    check(states == ["up_to_date"], f"the Drill is not generated: {operations}")
    drilled = found["drilled"]
    check("error" not in drilled, f"the Drill: {drilled}")
    taken = sorted(found["holes"][k]["center"] for k in drilled["picked"] + drilled["added"])
    wanted = sorted(thick)
    check(len(taken) == len(wanted)
          and all(near(a[0], b[0]) and near(a[1], b[1]) for a, b in zip(taken, wanted)),
          f"the Drill takes {taken}, not {wanted}")
    print("ok   the Drill takes the six NPT holes through the thick plates")
    print("PASS")


if __name__ == "__main__":
    main()
