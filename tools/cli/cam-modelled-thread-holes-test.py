# SPDX-License-Identifier: MIT
# check-all sources: core/model-cam/src/document/cam.rs core/model-cam/src/document/cam core/model-api/src/cam.rs
"""Make Hole Operations of holes whose modelled thread left no piece of their
drilled wall, on the geometry kernel (mitcad#7234).

A plate 80 x 40 x 10 with holes through it: two M6x1 (F2) with a radial
clearance, so that the thread's crest lies off the drilled wall, and one
1/2-14 NPT with Tapered (F3), whose thread is longer than the plate is thick.
The body has none of the three walls any more. A mill with a drill for each,
a spot drill, an M6 tap and an end mill.

One `mitcad-cli run` (CAM's first reading of the threads is slow; the document
keeps what it found) makes them, asks for the plan, adds the operations the
plan is to have and a Helical Bore on the taper hole's wall, and generates.
Checked: the plan has just the operations added, its Spot, two Drills and Tap
(a taper pipe thread is not tapped) naming their holes by the walls; every
operation is up to date; each Hole Selection has its hole as the picked one
and adds those alike; each operation goes down at its holes' axes.

  python3 cam-modelled-thread-holes-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(110)
NEAR = 1e-3  # mm

M6 = [[10.0, 10.0], [10.0, 30.0]]
NPT = [50.0, 20.0]
M6_WALLS = ["F2:hole0.wall", "F2:hole1.wall"]
NPT_WALL = "F3:hole0.wall"
DRILL_M6, DRILL_NPT, SPOT, TAP, END_MILL = 1, 2, 3, 4, 5


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def hole(points, diameter, thread):
    return {"cmd": "add_feature", "def": {
        "type": "hole", "participants": ["F1.b0"],
        "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                      "points": [[x, y, 10] for x, y in points]},
        "diameter": diameter, "extent": {"type": "through_all"},
        "thread": {**thread, "modeled": True}}}


def tool(number, name, shape, diameter, flute, rpm=1500, feed=200):
    return {"number": number, "name": name, "shape": shape, "diameter": diameter,
            "flute_length": flute, "length": flute + 30,
            "cutting": {"spindle_rpm": rpm, "feed": feed, "plunge_feed": feed}}


MACHINE = {
    "id": "mill",
    "machine": {
        "name": "Mill", "controller": "linuxcnc",
        "travel": {"min": [0, 0, -300], "max": [600, 400, 0]},
        "spindle": {"min_rpm": 100, "max_rpm": 12000, "spin_up_seconds": 1, "nose_diameter": 50,
                    "nose_length": 80},
        "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}},
    "tools": {"tools": [
        tool(DRILL_M6, "5 mm drill", {"kind": "drill", "point_angle": 118}, 5, 40),
        tool(DRILL_NPT, "17.5 mm drill", {"kind": "drill", "point_angle": 118}, 17.5, 60),
        tool(SPOT, "6 mm spot drill", {"kind": "spot_drill", "point_angle": 90}, 6, 12),
        tool(TAP, "M6 tap", {"kind": "tap", "pitch": 1.0}, 6, 20, 500, 500),
        tool(END_MILL, "10 mm flat end mill", {"kind": "flat"}, 10, 30, 6000, 900),
    ]}}

MAKE = [
    {"cmd": "add_feature", "def": {
        "type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
        "length": 80, "width": 40, "height": 10, "operation": "new_body"}},
    hole(M6, 5, {"designation": "M6x1", "class": "6H", "radial_clearance": 0.1}),
    hole([NPT], 17.4734, {"standard": "npt", "designation": "1/2-14 NPT", "taper": True}),
    {"expect": {"feature": "F2", "status": "ok", "body": "F1.b0", "no_face": M6_WALLS[0],
                "has_face": f"F2:thread({M6_WALLS[0]})"}},
    {"expect": {"feature": "F3", "status": "ok", "body": "F1.b0", "no_face": NPT_WALL,
                "has_face": f"F3:thread({NPT_WALL})"}},
    {"cmd": "cam_machine_put", "machine": MACHINE},
    {"cmd": "cam_setup_add", "setup": {"machine": "mill"}},
    {"query": {"query": "cam_hole_plan", "setup": 1, "spot_tool": SPOT,
               "tools": [{"group": 0, "tool": DRILL_M6}, {"group": 1, "tool": DRILL_NPT}]}},
]


def at_wall(face):
    return [{"kind": "point", "at": {"body": "F1.b0", "face": face}}]


SAME_THREAD = {"mode": "same_thread", "same_depth": True, "same_top": True}
PLANNED = [
    {"name": "Spot", "tool": SPOT, "inputs": at_wall(M6_WALLS[0]), "depths": {"bottom": -2.5},
     "kind": {"type": "drill", "cycle": "spot",
              "holes": {"mode": "diameter_range", "min": 4.917, "max": 17.473, "same_top": True}}},
    {"name": "Drill M6x1 - 6H (\u00d85)", "tool": DRILL_M6, "inputs": at_wall(M6_WALLS[0]),
     "depths": {"bottom": -10},
     "kind": {"type": "drill", "holes": SAME_THREAD, "tip_through": True}},
    {"name": "Drill 1/2-14 NPT (\u00d817.5)", "tool": DRILL_NPT, "inputs": at_wall(NPT_WALL),
     "depths": {"bottom": -10},
     "kind": {"type": "drill", "holes": SAME_THREAD, "tip_through": True}},
    {"name": "Tap M6x1 - 6H", "tool": TAP, "inputs": at_wall(M6_WALLS[0]),
     "depths": {"bottom": -10},
     "kind": {"type": "drill", "cycle": "tapping", "holes": SAME_THREAD}},
]
# Not in the plan: a Helical Bore on the taper hole's wall.
BORE = {"name": "Bore", "kind": {"type": "helical_bore", "pitch": 1}, "tool": END_MILL,
        "inputs": at_wall(NPT_WALL)}
OPERATIONS = [*PLANNED, BORE]
# A design's setups and operations are numbered together: setup 1's are 2, 3...
IDS = list(range(2, 2 + len(OPERATIONS)))
# The holes each planned one drills, and how many its Hole Selection adds: the
# Spot's range takes all three, the others the holes of their thread.
TAKEN = [(M6 + [NPT], 2), (M6, 1), ([NPT], 0), (M6, 1)]


def run(cli, folder, name, steps):
    """The steps' answers, one a step. Each step's time goes to a file, which
    a failure prints the end of."""
    with open(os.path.join(folder, f"{name}.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    args = [cli, "run", f"{name}.json", "--answers", f"{name}-answers.json"]
    errors = os.path.join(folder, f"{name}-errors.txt")
    with open(errors, "w", encoding="utf-8") as f:
        try:
            ended = subprocess.run(args, cwd=folder, stdout=subprocess.DEVNULL, stderr=f,
                                   env={**os.environ, "MITCAD_LOG_TIMING": "1"},
                                   timeout=TIMEOUT, check=False).returncode
        except subprocess.TimeoutExpired:
            ended = f"not ended in {TIMEOUT} s"
    with open(errors, encoding="utf-8", errors="replace") as f:
        told = "".join(f.readlines()[-60:])
    check(ended == 0, f"{name} ({ended}):\n{told}")
    with open(os.path.join(folder, f"{name}-answers.json"), encoding="utf-8") as f:
        answers = json.load(f)
    print(f"ok   {name}: {len(steps)} steps")
    return [json.loads(a) if isinstance(a, str) else a for a in answers]


def kind_of(operation):
    return operation["kind"].get("cycle", "drill")


def check_plan(plan):
    threads = [(row["thread"], row["count"]) for row in plan["rows"]]
    check(threads == [("M6x1 - 6H", 2), ("1/2-14 NPT", 1)], f"the groups: {plan['rows']}")
    check(not plan["tools"], f"tools to add, all are at hand: {plan['tools']}")
    planned = [(kind_of(o), o["tool"]) for o in plan["operations"]]
    check(planned == [("spot", SPOT), ("drill", DRILL_M6), ("drill", DRILL_NPT), ("tapping", TAP)],
          f"the operations: {planned}")
    for operation, added in zip(plan["operations"], PLANNED):
        for picked in operation["inputs"]:
            check(picked["at"].get("face") in [*M6_WALLS, NPT_WALL],
                  f"{operation['name']} does not name a wall: {picked}")
        check(operation == added, f"planned {operation}, added {added}")


def goes_down_at(operation):
    """The places in work X and Y an operation goes into the plate at."""
    at = []
    for move in operation["toolpath"]["moves"]:
        x, y, z = move["to"]
        if z < -0.5 and not any(abs(x - p[0]) < NEAR and abs(y - p[1]) < NEAR for p in at):
            at.append([round(x, 3), round(y, 3)])
    return sorted(at)


def check_generated(added, operations, paths):
    given = [a["operation"] for a in added]
    check(given == IDS, f"the operations are numbered {given}, not {IDS}")
    told = {p["id"]: p.get("error") for p in paths}
    states = [(o["name"], o["state"], told.get(o["id"])) for o in operations]
    check(len(states) == len(IDS) and all(s == "up_to_date" and not e for _, s, e in states),
          f"not generated: {states}")
    check([p["id"] for p in paths] == IDS, f"the toolpaths of {list(told)}")
    print(f"ok   generated: {[name for name, _, _ in states]}")


def check_taken(operation, path, found, taken):
    name, drilled, (places, more) = operation["name"], found["drilled"], taken
    check("error" not in drilled, f"{name}: {drilled}")
    check((len(drilled["picked"]), len(drilled["added"])) == (1, more),
          f"{name}: picks and adds {drilled}")
    holes = [found["holes"][k] for k in drilled["picked"] + drilled["added"]]
    check(sorted(h["center"] for h in holes) == places, f"{name}: {holes}")
    check(all(h["thread"]["modelled"] and h["top"] == 0 and h["bottom"] == -10 for h in holes),
          f"{name}: not the whole holes: {holes}")
    check("toolpath" in path, f"{name}: no toolpath: {path}")
    check(goes_down_at(path) == places, f"{name}: goes down at {goes_down_at(path)}")
    print(f"ok   {name}: {places}")


def check_bore(path):
    check("toolpath" in path, f"the Helical Bore has no toolpath: {path}")
    lowest = min(move["to"][2] for move in path["toolpath"]["moves"])
    check(lowest < -10 + NEAR, f"the Helical Bore goes down to {lowest} only")
    print(f"ok   the Helical Bore: down to {lowest}")


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = os.path.abspath(options.cli)
    folder = os.path.abspath(options.work)
    os.makedirs(folder, exist_ok=True)

    steps = [*MAKE]
    steps += [{"cmd": "cam_operation_add", "setup": 1, "operation": o} for o in OPERATIONS]
    steps += [{"cmd": "cam_generate", "setup": 1},
              {"query": {"query": "cam_operations", "setup": 1}},
              {"query": {"query": "cam_toolpaths", "setup": 1}}]
    asked = len(steps)
    steps += [{"query": {"query": "cam_holes", "setup": 1, "operation": k}}
              for k in IDS[:len(PLANNED)]]
    answers = run(cli, folder, "holes", steps)
    check(len(answers) == len(steps), f"{len(answers)} answers to {len(steps)} steps")
    added = answers[len(MAKE):len(MAKE) + len(OPERATIONS)]
    operations, paths = (a["operations"] for a in answers[asked - 2:asked])

    # Each part is checked, whatever the ones before it said.
    parts = [(check_plan, answers[len(MAKE) - 1]), (check_generated, added, operations, paths)]
    parts += [(check_taken, *of) for of in zip(PLANNED, paths, answers[asked:], TAKEN)]
    parts += [(check_bore, paths[-1])]
    failed = []
    for part, *of in parts:
        try:
            part(*of)
        except SystemExit as told:
            failed.append(str(told))
    if failed:
        sys.exit("\n".join(failed))
    print("PASS")


if __name__ == "__main__":
    main()
