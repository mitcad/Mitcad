# SPDX-License-Identifier: MIT
# check-all sources: core/model-cam/src/document/cam.rs core/model-cam/src/document/cam core/model-api/src/cam.rs
"""Holes whose modelled thread runs along a part of their drilled wall, on the
geometry kernel (mitcad#7239).

A plate 100 x 40 x 20 with M6x1 holes 8 deep: two with a modelled thread 5 long
with a radial clearance (F2: the thread takes the wall along its part and
leaves the lower 3 mm), two with a cosmetic thread (F3), and a 1/2-14 NPT
through hole with Tapered (F4), whose taper ends in the plate, with the wall
left under it. A cut (F5) then lowers the plate's top by 2 mm over the second
hole of F2.

One `mitcad-cli run` makes them, asks for the holes and for Make Hole
Operations' plan, adds a Spot and Drills picked on the pieces left, a Thread
Milling on the face of an M6 piece and a Helical Bore on the taper hole's, and
generates. Checked: every hole goes from its start to its bottom in one step at
its drilled diameter, the one under the cut from the cut's floor; the plan's
Spots start at the holes' starts and its Drills go to their bottoms; Only Same
Hole Depth and Only Same Z Top take the three M6 holes at the plate's top
alike; the thread is milled from the hole's start and the bore goes through. A
run that fails or does not end prints its steps' times; of a run that ends,
every part that fails is printed.

  python3 cam-part-thread-holes-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(60)
NEAR = 2e-3  # mm

CLEARANCE = [25.0, 10.0]
LOWERED = [90.0, 20.0]
COSMETIC = [[10.0, 30.0], [25.0, 30.0]]
NPT = [55.0, 20.0]
NPT_DRILL = 17.4734
M6_BORE = 4.9175  # its basic minor diameter
M6_WALL, LOWERED_WALL, NPT_WALL = "F2:hole0.wall", "F2:hole1.wall", "F4:hole0.wall"
DRILL_M6, DRILL_NPT, SPOT, THREAD_MILL, END_MILL = 1, 2, 3, 4, 5


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def near(value, wanted):
    return value is not None and abs(value - wanted) < NEAR


def hole(points, diameter, extent, thread):
    return {"cmd": "add_feature", "def": {
        "type": "hole", "participants": ["F1.b0"],
        "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                      "points": [[x, y, 20] for x, y in points]},
        "diameter": diameter, "extent": extent, "thread": thread}}


def m6(points, **more):
    return hole(points, 5, {"type": "distance", "depth": 8},
                {"designation": "M6x1", "class": "6H", **more})


def tool(number, name, shape, diameter, flute, rpm=1500, feed=200):
    return {"number": number, "name": name, "shape": shape, "diameter": diameter,
            "flute_length": flute, "length": max(flute + 30, 40),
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
        tool(THREAD_MILL, "4 mm thread mill", {"kind": "thread_mill", "angle": 60}, 4, 1.5,
             6000, 300),
        tool(END_MILL, "10 mm flat end mill", {"kind": "flat"}, 10, 30, 6000, 900),
    ]}}


def piece_left(feature, face):
    return {"expect": {"feature": feature, "status": "ok", "body": "F1.b0", "has_face": face}}


# The groups of the plan are in the holes' order, by diameter: the taper hole
# is the last of four.
MAKE = [
    {"cmd": "add_feature", "def": {
        "type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
        "length": 100, "width": 40, "height": 20, "operation": "new_body"}},
    m6([CLEARANCE, LOWERED], modeled=True, length=5, radial_clearance=0.1),
    m6(COSMETIC),
    hole([NPT], NPT_DRILL, {"type": "through_all"},
         {"standard": "npt", "designation": "1/2-14 NPT", "taper": True, "modeled": True}),
    {"cmd": "add_feature", "def": {
        "type": "box", "plane": {"origin": [0, 0, 18], "normal": [0, 0, 1]}, "corner": [80, 0],
        "length": 20, "width": 40, "height": 2, "operation": "cut"}},
    piece_left("F2", M6_WALL),
    piece_left("F2", LOWERED_WALL),
    piece_left("F4", NPT_WALL),
    {"expect": {"feature": "F5", "status": "ok"}},
    {"cmd": "cam_machine_put", "machine": MACHINE},
    {"cmd": "cam_setup_add", "setup": {"machine": "mill"}},
    {"query": {"query": "cam_holes", "setup": 1}},
    {"query": {"query": "cam_hole_plan", "setup": 1, "spot_tool": SPOT, "tap": False,
               "tools": [{"group": k, "tool": DRILL_M6} for k in range(3)]
               + [{"group": 3, "tool": DRILL_NPT}]}},
]


def on(face):
    return [{"kind": "point", "at": {"body": "F1.b0", "face": face}}]


SAME_THREAD = {"mode": "same_thread", "same_depth": True, "same_top": True}


def drill(name, number, face, bottom):
    return {"name": name, "tool": number, "inputs": on(face), "depths": {"bottom": bottom},
            "kind": {"type": "drill", "holes": SAME_THREAD}}


# The operations added: the holes each of the first four takes are asked for.
OPERATIONS = [
    {"name": "Spot", "tool": SPOT, "inputs": on(M6_WALL), "depths": {"bottom": -2},
     "kind": {"type": "drill", "cycle": "spot",
              "holes": {"mode": "diameter_range", "min": 4.9, "max": 17.5, "same_top": True}}},
    drill("Drill M6", DRILL_M6, M6_WALL, -8),
    drill("Drill M6 lowered", DRILL_M6, LOWERED_WALL, -8),
    drill("Drill NPT", DRILL_NPT, NPT_WALL, -20),
    {"name": "Thread", "kind": {"type": "thread_mill", "already_drilled": True},
     "tool": THREAD_MILL, "inputs": on(M6_WALL)},
    {"name": "Bore", "kind": {"type": "helical_bore", "pitch": 1},
     "tool": END_MILL, "inputs": on(NPT_WALL)},
]
# A design's setups and operations are numbered together: setup 1's are 2, 3...
IDS = range(2, 2 + len(OPERATIONS))
AT_TOP = sorted([CLEARANCE, *COSMETIC])
TAKEN = [sorted([*AT_TOP, NPT]), AT_TOP, [LOWERED], [NPT]]


def run(cli, folder, steps):
    """The steps' answers, one a step. The steps' times go to a file, whose
    end a failure prints."""
    with open(os.path.join(folder, "steps.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    told = os.path.join(folder, "steps.txt")
    with open(told, "w", encoding="utf-8") as f:
        try:
            ended = subprocess.run([cli, "run", "steps.json", "--answers", "answers.json"],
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


def check_holes(found):
    wanted = [(place, 0, -8, M6_BORE) for place in AT_TOP]
    wanted += [(LOWERED, -2, -8, M6_BORE), (NPT, 0, -20, NPT_DRILL)]
    for place, top, bottom, diameter in wanted:
        h = at(found, place)
        check(h["kind"] == "hole" and len(h["steps"]) == 1, f"not one step: {h}")
        check(near(h["top"], top) and near(h["bottom"], bottom)
              and near(h["depth"], top - bottom), f"not from {top} to {bottom}: {h}")
        check(near(h["diameter"], diameter), f"not {diameter} wide: {h}")
        check(h["open"] is True and h["partial"] is False, f"not open and whole: {h}")
        check(h["countersink"] is False, f"countersunk: {h}")
        print(f"ok   hole at {place}: {h['top']} to {h['bottom']}")
    end = at(found, NPT)["end"]
    check(end == "through", f"the taper hole ends {end}")


def check_plan(plan):
    check(not plan["tools"], f"tools to add, all are at hand: {plan['tools']}")
    depth = plan["spot"]["depth"]
    spots = [o for o in plan["operations"] if o["kind"].get("cycle") == "spot"]
    bottoms = sorted(o["depths"]["bottom"] for o in spots)
    check(len(bottoms) == 2 and near(bottoms[0], -2 - depth) and near(bottoms[1], -depth),
          f"the Spots go to {bottoms}, {depth} deep")
    drills = [o for o in plan["operations"] if o not in spots]
    bottoms = sorted(o["depths"]["bottom"] for o in drills)
    check(len(bottoms) == 3 and near(bottoms[0], -20) and near(bottoms[1], -8)
          and near(bottoms[2], -8), f"the Drills go to {bottoms}")
    check(all(o["kind"]["holes"] == SAME_THREAD for o in drills), f"the Drills' holes: {drills}")
    print(f"ok   plan: {[o['name'] for o in plan['operations']]}")


def arcs(operation):
    """The lowest and the highest work Z of an operation's arcs, where each
    starts and ends (a thread's first ends a quarter pitch up)."""
    check("toolpath" in operation, f"no toolpath: {operation}")
    moves = operation["toolpath"]["moves"]
    heights = [m["to"][2] for pair in zip(moves, moves[1:]) if pair[1].get("center") for m in pair]
    check(heights, f"no arcs: {operation['name']}")
    return min(heights), max(heights)


def check_generated(added, operations, paths):
    given = [a["operation"] for a in added]
    check(given == list(IDS), f"the operations are numbered {given}, not {list(IDS)}")
    told = {p["id"]: p.get("error") for p in paths}
    states = [(o["name"], o["state"], told.get(o["id"])) for o in operations]
    check(len(states) == len(IDS) and all(s == "up_to_date" and not e for _, s, e in states),
          f"not generated: {states}")
    print(f"ok   generated: {[name for name, _, _ in states]}")


def check_taken(operation, answer, wanted):
    """Each by one pick and its Hole Selection."""
    drilled = answer["drilled"]
    check("error" not in drilled, f"{operation['name']}: {drilled}")
    taken = sorted(answer["holes"][k]["center"] for k in drilled["picked"] + drilled["added"])
    check(taken == wanted, f"{operation['name']} takes {taken}, not {wanted}")
    print(f"ok   {operation['name']}: {taken}")


def check_thread(operation):
    low, high = arcs(operation)
    check(near(low, -5) and high > -NEAR, f"the thread is milled from {high} to {low}")
    print(f"ok   thread: {high} to {low}")


def check_bore(operation):
    low, _ = arcs(operation)
    check(low < -20 + NEAR, f"the Helical Bore goes down to {low} only")
    print(f"ok   bore: down to {low}")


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
              for k in IDS[:len(TAKEN)]]
    answers = run(cli, folder, steps)
    check(len(answers) == len(steps), f"{len(answers)} answers to {len(steps)} steps")
    found, plan = answers[len(MAKE) - 2:len(MAKE)]
    operations, paths = (a["operations"] for a in answers[asked - 2:asked])

    parts = [(check_holes, found), (check_plan, plan),
             (check_generated, answers[len(MAKE):len(MAKE) + len(OPERATIONS)], operations, paths)]
    parts += [(check_taken, *taken) for taken in zip(OPERATIONS, answers[asked:], TAKEN)]
    parts += [(check_thread, paths[-2]), (check_bore, paths[-1])]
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
