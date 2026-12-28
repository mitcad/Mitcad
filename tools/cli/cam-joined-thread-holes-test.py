# SPDX-License-Identifier: MIT
# check-all sources: core/model-cam/src/document/cam/holes.rs core/model/src/body_history.rs core/model/src/document/threaded_bores.rs core/model/src/document/threads/wall_threads.rs core/model/src/features/combine.rs
"""The threaded holes CAM finds on a body that theirs was joined to after the
thread, on the geometry kernel (mitcad#7251).

- A plate 20 thick with a plain 5 mm hole 8 deep with a modelled M6x1 Thread
  feature (it takes the whole wall), a through hole tapped 1/2-14 NPT with a
  cosmetic thread that tapers and a blind hole tapped M6x1 with an undercut,
  moved beside another plate, joined to it, and the whole scaled by 1.5.
- A hole through two plates on each other, threaded in both by one Thread
  feature, which are then joined: one hole through them.
- A boss with a threaded through hole, sunk 4 mm into the plate it is joined
  to, which fills the hole's end: a blind hole down to the plate.

One `mitcad-cli run` makes them and asks for the holes. Checked: every hole
goes from its start to its bottom, in one step at its diameter there, with the
thread it has there, on the body it was joined to.

  python3 cam-joined-thread-holes-test.py --cli <mitcad-cli> --work <folder>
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
M6_BORE = 4.9175
PLAIN, GROOVED, TAPER = [15.0, 30.0], [45.0, 30.0], [80.0, 30.0]
THROUGH_BOTH, IN_BOSS = [20.0, 320.0], [90.0, 320.0]
M6 = {"designation": "M6x1", "class": "6H"}
NPT = {"standard": "npt", "designation": "1/2-14 NPT", "taper": True}
BLIND, THROUGH = {"type": "distance", "depth": 8}, {"type": "through_all"}


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def near(value, wanted):
    return value is not None and abs(value - wanted) < NEAR


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def box(z, corner, size):
    """A box from `z` up, a body of its own."""
    return add({"type": "box", "plane": {"origin": [0, 0, z], "normal": [0, 0, 1],
                                         "x_axis": [1, 0, 0]},
                "corner": corner, "length": size[0], "width": size[1], "height": size[2],
                "operation": "new_body"})


def hole(bodies, at, diameter, extent, **more):
    """A hole in the top, at Z 20, of the first of the boxes `bodies`."""
    return add({"type": "hole", "participants": [f"{body}.b0" for body in bodies],
                "placement": {"type": "face", "body": f"{bodies[0]}.b0", "face": f"{bodies[0]}:top",
                              "points": [[*at, 20]]},
                "diameter": diameter, "extent": extent, **more})


def thread(bodies, of):
    """A modelled M6x1 on the wall of the hole `of` in each of the bodies."""
    return add({"type": "thread", "thread": M6, "modeled": True,
                "faces": [{"body": f"{body}.b0", "face": f"{of}:hole0.wall"} for body in bodies]})


def join(target, tool):
    return add({"type": "combine", "target": f"{target}.b0", "tools": [f"{tool}.b0"],
                "operation": "join"})


FEATURES = [
    box(0, [0, 0], [110, 60, 20]),  # F1
    box(0, [0, 100], [110, 60, 20]),  # F2
    hole(["F2"], [PLAIN[0], 100 + PLAIN[1]], 5, BLIND),  # F3
    thread(["F2"], "F3"),  # F4
    hole(["F2"], [GROOVED[0], 100 + GROOVED[1]], 5, BLIND, thread={**M6, "undercut": {}}),  # F5
    hole(["F2"], [TAPER[0], 100 + TAPER[1]], NPT_DRILL, THROUGH, thread=NPT),  # F6
    add({"type": "move", "bodies": ["F2.b0"],
         "transform": {"type": "translate_xyz", "x": 110, "y": -100, "z": 0}}),  # F7
    join("F1", "F2"),  # F8
    add({"type": "scale", "bodies": ["F1.b0"], "scale": {"type": "uniform", "factor": 1.5},
         "point": {"type": "fixed", "point": [0, 0, 20]}}),  # F9
    box(10, [0, 300], [40, 40, 10]),  # F10
    box(2, [0, 300], [40, 40, 8]),  # F11
    hole(["F10", "F11"], THROUGH_BOTH, 5, THROUGH),  # F12
    thread(["F10", "F11"], "F12"),  # F13
    join("F11", "F10"),  # F14
    box(2, [60, 300], [60, 40, 8]),  # F15
    box(6, [80, 310], [20, 20, 14]),  # F16
    hole(["F16"], IN_BOSS, 5, THROUGH),  # F17
    thread(["F16"], "F17"),  # F18
    join("F15", "F16"),  # F19
]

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

STEPS = [
    *FEATURES,
    *[{"expect": {"feature": f"F{k}", "status": "ok"}} for k in range(1, len(FEATURES) + 1)],
    {"cmd": "cam_machine_put", "machine": MACHINE},
    {"cmd": "cam_setup_add", "setup": {"machine": "mill"}},
    {"query": {"query": "cam_holes", "setup": 1}},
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


def check_hole(found, body, designation, modelled, place, bottom, diameter, end):
    there = [h for h in found["holes"]
             if near(h["center"][0], place[0]) and near(h["center"][1], place[1])]
    check(len(there) == 1, f"at {place}: {there}; holes at "
                           f"{[(h['center'], h['faces']) for h in found['holes']]}")
    h = there[0]
    check(h["kind"] == "hole" and h["open"] is True and h["partial"] is False,
          f"not an open, whole hole: {h}")
    check(h["body"] == body, f"not a hole of {body}: {h}")
    check(len(h["steps"]) == 1 and h["countersink"] is False, f"not one plain step: {h}")
    check(near(h["top"], 0) and near(h["bottom"], bottom), f"not from 0 to {bottom}: {h}")
    check(near(h["diameter"], diameter), f"not {diameter} wide: {h}")
    check(h["end"] == end, f"its end is not {end}: {h}")
    size = h["thread"]
    check(size is not None and size["designation"] == designation
          and size["modelled"] is modelled, f"its thread is not {designation}: {h}")
    print(f"ok   {designation} hole at {place}: {diameter} wide, 0 to {bottom}")


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    folder = os.path.abspath(options.work)
    os.makedirs(folder, exist_ok=True)
    found = run(os.path.abspath(options.cli), folder, STEPS)[-1]

    def there(at):
        return [1.5 * (110 + at[0]), 1.5 * at[1]]

    for body, designation, modelled, place, bottom, diameter, end in [
            ("F1.b0", "M9x1.25 - 6H", True, there(PLAIN), -12, 7.5, "drill_point"),
            ("F1.b0", "M9x1.25 - 6H", False, there(GROOVED), -12, 1.5 * M6_BORE,
             "drill_point"),
            ("F1.b0", "3/4-14 NPT", False, there(TAPER), -30, 1.5 * NPT_DRILL, "through"),
            ("F11.b0", "M6x1 - 6H", True, THROUGH_BOTH, -18, 5, "through"),
            ("F15.b0", "M6x1 - 6H", True, IN_BOSS, -10, 5, "flat")]:
        check_hole(found, body, designation, modelled, place, bottom, diameter, end)
    check(len(found["holes"]) == 5,
          f"{len(found['holes'])} holes and bosses, not 5: {found['holes']}")
    print("PASS")


if __name__ == "__main__":
    main()
