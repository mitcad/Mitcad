# SPDX-License-Identifier: MIT
# check-all sources: core/model-cam/src/document/cam/holes.rs core/model/src/document/threaded_bores.rs core/model/src/document/threads/wall_threads.rs core/model/src/features/thread.rs core/model/src/features/dressup_copies.rs core/model/src/features/derive.rs
"""The holes CAM finds that Thread features threaded, and threaded holes in
smaller copies and in moved and derived bodies, on the geometry kernel
(mitcad#7247).

A plate 20 thick (F1) has a plain 5 mm hole 8 deep (F2) with a modelled M6x1
Thread feature (F3), a pattern of both (F4), one of both at half size (F5), a
plain through hole (F6) with a cosmetic 1/2-14 NPT Thread feature that tapers
(F7), a tapped M6 hole (F8) and a pattern of it at half size (F9). A block in
a component of its own (F10) has a hole (F11) with a modelled Thread feature
(F12), is turned and moved down (F13), derived into another component (F14)
and moved there (F15).

One `mitcad-cli run` makes them and asks for the holes, with a Drill on the
tapped hole and Same Thread. Checked: every hole goes from its start to its
bottom (a blind one's drill point under it), in one step at its drilled
diameter, with its own thread: M6x1, the smaller copies' M3x0.5, the taper's;
the Drill takes every M6x1 hole, those of the Thread features too, and no other,
and generated it goes down at each of them, the moved and the derived one too.

  python3 cam-thread-feature-holes-test.py --cli <mitcad-cli> --work <folder>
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
# A tapped hole is bored at its thread's basic minor diameter.
M6_BORE, M3_BORE = 4.9175, 2.4587
M6, M3, NPT = "M6x1 - 6H", "M3x0.5 - 6H", "1/2-14 NPT"
HOLE, COPY, SMALLER = [15.0, 15.0], [40.0, 15.0], [15.0, 45.0]
TAPER = [85.0, 20.0]
TAPPED, TAPPED_SMALLER = [40.0, 45.0], [60.0, 45.0]
# The block's hole at (15, 15) of its component, which is 100 along Y: turned
# to (85, 15) there, then its derived copy moved 100 along Y.
MOVED, DERIVED = [85.0, 115.0], [85.0, 215.0]


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def near(value, wanted):
    return value is not None and abs(value - wanted) < NEAR


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def box(size):
    return add({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
                "length": size[0], "width": size[1], "height": 20, "operation": "new_body"})


def hole(block, at, diameter, extent, **more):
    return add({"type": "hole", "participants": [f"{block}.b0"],
                "placement": {"type": "face", "body": f"{block}.b0", "face": f"{block}:top",
                              "points": [[*at, 20]]},
                "diameter": diameter, "extent": extent, **more})


def thread(block, bore, size, **more):
    return add({"type": "thread", "thread": size,
                "faces": [{"body": f"{block}.b0", "face": f"{bore}:hole0.wall"}], **more})


def pattern(features, axis, distance, size):
    return add({"type": "rectangular_pattern",
                "objects": {"type": "features", "features": features},
                "direction1": {"axis": {"type": "origin", "axis": axis}, "quantity": 2,
                               "distance": distance, "size_step": size},
                "distance_type": "spacing"})


def ok(feature):
    return {"expect": {"feature": feature, "status": "ok"}}


BLIND, THROUGH = {"type": "distance", "depth": 8}, {"type": "through_all"}
METRIC = {"designation": "M6x1", "class": "6H"}
MACHINE = {
    "id": "mill",
    "machine": {
        "name": "Mill", "controller": "linuxcnc",
        "travel": {"min": [0, 0, -300], "max": [600, 400, 0]},
        "spindle": {"min_rpm": 100, "max_rpm": 12000, "spin_up_seconds": 1, "nose_diameter": 50,
                    "nose_length": 80},
        "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}},
    "tools": {"tools": [{
        "number": 1, "name": "5 mm drill", "shape": {"kind": "drill", "point_angle": 118},
        "diameter": 5, "flute_length": 40, "length": 70,
        "cutting": {"spindle_rpm": 1500, "feed": 200, "plunge_feed": 200}}]},
}
DRILL = {"name": "Drill", "kind": {"type": "drill", "holes": {"mode": "same_thread"}},
         "tool": 1, "depths": {"bottom": -7},
         "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F8:hole0.wall"}}]}

STEPS = [
    box([110, 60]),
    hole("F1", HOLE, 5, BLIND),
    thread("F1", "F2", METRIC, modeled=True),
    pattern(["F2", "F3"], "x", 25, 100),
    pattern(["F2", "F3"], "y", 30, 50),
    hole("F1", TAPER, NPT_DRILL, THROUGH),
    thread("F1", "F6", {"standard": "npt", "designation": "1/2-14 NPT"}, taper=True),
    hole("F1", TAPPED, 5, BLIND, thread=METRIC),
    pattern(["F8"], "x", 20, 50),
    {"cmd": "create_component", "name": "Block", "transform": {"translation": [0, 100, 0]}},
    box([60, 40]),
    hole("F10", [15, 15], 5, BLIND),
    thread("F10", "F11", METRIC, modeled=True),
    # A quarter turn, (x, y) to (100 - y, x), and 5 down.
    add({"type": "move", "bodies": ["F10.b0"], "transform": {
        "type": "free", "matrix": [[0, -1, 0, 100], [1, 0, 0, 0], [0, 0, 1, -5]]}}),
    {"cmd": "activate_component", "component": "C0"},
    {"cmd": "create_component", "name": "Copy", "transform": {"translation": [130, 0, 0]}},
    add({"type": "derive", "bodies": ["F10.b0"], "links": {"F10.b0": {"source": "O1"}}}),
    add({"type": "move", "bodies": ["F14.b0"],
         "transform": {"type": "translate_xyz", "x": 0, "y": 100, "z": 0}}),
    {"cmd": "activate_component", "component": "C0"},
    *[ok(f"F{k}") for k in range(1, 16)],
    {"cmd": "cam_machine_put", "machine": MACHINE},
    {"cmd": "cam_setup_add", "setup": {"machine": "mill"}},
    {"cmd": "cam_operation_add", "setup": 1, "operation": DRILL},
    {"cmd": "cam_generate", "setup": 1},
    # Setups and operations are numbered together: the setup is 1, the Drill 2.
    {"query": {"query": "cam_holes", "setup": 1, "operation": 2}},
    {"query": {"query": "cam_operations", "setup": 1}},
    {"query": {"query": "cam_toolpaths", "setup": 1}},
]

# Each hole's place, body, start, bottom, drilled diameter, thread and whether
# the thread is modelled.
HOLES = [
    (HOLE, "F1.b0", 0, -8, 5, M6, True),
    (COPY, "F1.b0", 0, -8, 5, M6, True),
    # (A copy of another size is as deep as the hole.)
    (SMALLER, "F1.b0", 0, -8, 2.5, M3, True),
    (TAPER, "F1.b0", 0, -20, NPT_DRILL, NPT, False),
    (TAPPED, "F1.b0", 0, -8, M6_BORE, M6, False),
    (TAPPED_SMALLER, "F1.b0", 0, -8, M3_BORE, M3, False),
    (MOVED, "F10.b0", -5, -13, 5, M6, True),
    (DERIVED, "F14.b0", -5, -13, 5, M6, True),
]


def run(cli, folder, steps):
    """The steps' answers, one a step."""
    with open(os.path.join(folder, "holes.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    result = subprocess.run([cli, "run", "holes.json", "--answers", "answers.json"], cwd=folder,
                            capture_output=True, text=True, encoding="utf-8", timeout=TIMEOUT,
                            check=False)
    check(result.returncode == 0, f"run ({result.returncode}):\n{result.stdout}{result.stderr}")
    with open(os.path.join(folder, "answers.json"), encoding="utf-8") as f:
        answers = json.load(f)
    print(f"ok   {len(steps)} steps")
    return [json.loads(a) if isinstance(a, str) else a for a in answers]


def check_hole(found, place, body, top, bottom, diameter, name, modelled):
    there = [h for h in found["holes"]
             if near(h["center"][0], place[0]) and near(h["center"][1], place[1])]
    check(len(there) == 1, f"at {place}: {there}; holes at "
                           f"{[(h['center'], h['faces']) for h in found['holes']]}")
    h = there[0]
    check(h["kind"] == "hole" and h["open"] is True and h["partial"] is False,
          f"not an open, whole hole: {h}")
    check(h["body"] == body, f"not a hole of {body}: {h}")
    check(len(h["steps"]) == 1 and h["countersink"] is False, f"not one plain step: {h}")
    check(near(h["top"], top) and near(h["bottom"], bottom),
          f"not from {top} to {bottom}: {h}")
    check(near(h["diameter"], diameter), f"not {diameter} wide: {h}")
    # (A blind hole has the Hole feature's own 118° drill point under its wall.)
    end = "through" if place == TAPER else "drill_point"
    check(h["end"] == end, f"its end is not {end}: {h}")
    check(h["thread"] is not None and h["thread"]["designation"] == name
          and h["thread"]["modelled"] is modelled, f"not its {name} thread: {h}")
    print(f"ok   {name} hole at {place}: {h['top']} to {h['bottom']}")


def goes_down_at(path):
    """The places in work X and Y an operation goes into the bodies at."""
    at = []
    for move in path["toolpath"]["moves"]:
        x, y, z = move["to"]
        if z < -0.5 and not any(near(x, p[0]) and near(y, p[1]) for p in at):
            at.append([x, y])
    return at


def same_places(found, wanted):
    return len(found) == len(wanted) and all(
        any(near(a[0], b[0]) and near(a[1], b[1]) for a in found) for b in wanted)


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    folder = os.path.abspath(options.work)
    os.makedirs(folder, exist_ok=True)
    found, operations, paths = run(os.path.abspath(options.cli), folder, STEPS)[-3:]

    for one in HOLES:
        check_hole(found, *one)
    check(len(found["holes"]) == len(HOLES),
          f"{len(found['holes'])} holes and bosses, not {len(HOLES)}: {found['holes']}")

    drilled = found["drilled"]
    check("error" not in drilled, f"the Drill: {drilled}")
    taken = [found["holes"][k]["center"] for k in drilled["picked"] + drilled["added"]]
    wanted = [place for place, *_, name, _ in HOLES if name == M6]
    check(same_places(taken, wanted), f"the Drill takes {taken}, not {wanted}")
    print(f"ok   the Drill with Same Thread takes the {len(wanted)} M6x1 holes")

    drill, path = operations["operations"][0], paths["operations"][0]
    check(drill["state"] == "up_to_date" and "toolpath" in path,
          f"the Drill is not generated: {drill}, {path.get('error')}")
    down = goes_down_at(path)
    check(same_places(down, wanted), f"the Drill goes down at {down}, not at {wanted}")
    print("ok   the Drill goes down at each of them")
    print("PASS")


if __name__ == "__main__":
    main()
