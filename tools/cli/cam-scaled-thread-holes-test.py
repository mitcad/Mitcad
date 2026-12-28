# SPDX-License-Identifier: MIT
# check-all sources: core/model-cam/src/document/cam/holes.rs core/model/src/body_history.rs core/model/src/document/scaled_threads.rs core/model/src/document/threaded_bores.rs core/model/src/document/threads.rs core/model/src/document/threads/wall_threads.rs core/model/src/features/moves.rs core/model/src/features/scale.rs geometry/src/transform.cpp
"""The threaded holes CAM finds in bodies scaled after their threads, on the
geometry kernel (mitcad#7248), and the sizes and places the threads have there
(mitcad#7249).

Three plates 20 thick, each with a plain 5 mm hole 8 deep with an M6x1 Thread
feature, a hole tapped M6x1, a through hole tapped 1/2-14 NPT with a cosmetic
thread that tapers (it takes a part of the wall) and a plain 6 mm hole 8 deep,
a cut circle of no Hole feature. The M6x1 threads of the first two plates are
modelled: the Thread feature's takes the whole wall, the crests of the tapped
hole's are what is left of its wall. A Scale about a corner of its top scales
the first plate by 1.5, the others by 1.25 across the holes and by 2 along
them. The second keeps its cylinders and cones so (mitcad#7355). The third has
a groove across its underside, which that Scale puts out of round: all its
faces are splines then, and the holes are found by what those lie on
(mitcad#7423). Its threads are cosmetic: modelled ones as splines came out as
no valid body.

One `mitcad-cli run` makes them and asks for the holes and the threads, and
whether a wall of the third plate is a spline.
Checked: every hole goes from its start to its bottom (a blind one of a Hole
feature has its drill point under it), in one step at its scaled diameter, with
the thread the `threads` query lists for its feature: the size of its series at
or below the scaled one. The Thread feature's is listed along the whole wall
where the body is, as wide as it is there.

  python3 cam-scaled-thread-holes-test.py --cli <mitcad-cli> --work <folder>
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
PLAIN, TAPPED, TAPER, CIRCLE = [15.0, 30.0], [45.0, 30.0], [80.0, 30.0], [100.0, 30.0]
METRIC = {"designation": "M6x1", "class": "6H"}
NPT = {"standard": "npt", "designation": "1/2-14 NPT", "taper": True}
BLIND, THROUGH = {"type": "distance", "depth": 8}, {"type": "through_all"}
# Each plate's first feature, its corner along Y, what it is scaled by across
# and along its holes, whether its M6x1 threads are modelled, and whether it has
# the groove that leaves it spline walls.
PLATES = [(1, 0.0, 1.5, 1.5, True, False), (8, 200.0, 1.25, 2.0, True, False),
          (15, 300.0, 1.25, 2.0, False, True)]
# What an M6x1 and a 1/2-14 NPT are in the plates.
SIZES = {1: ("M9x1.25", "3/4-14 NPT"), 8: ("M7x1", "3/4-14 NPT"), 15: ("M7x1", "3/4-14 NPT")}
# The wall of the grooved plate's cut circle.
SPLINE_WALL = {"body": "F15.b0", "face": "F20:side0"}


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def near(value, wanted):
    return value is not None and abs(value - wanted) < NEAR


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def plate(first, corner, across, along, modelled, grooved):
    """A plate's features, the box, the holes and the thread, the groove, the
    scale, each of which must be built."""
    box, body = f"F{first}", f"F{first}.b0"

    def hole(at, diameter, extent, **more):
        return add({"type": "hole", "participants": [body],
                    "placement": {"type": "face", "body": body, "face": f"{box}:top",
                                  "points": [[at[0], corner + at[1], 20]]},
                    "diameter": diameter, "extent": extent, **more})

    scale = ({"type": "uniform", "factor": across} if across == along
             else {"type": "non_uniform", "x": across, "y": across, "z": along})
    # 6 wide along Y, half of it in the plate, between the holes.
    groove = add({"type": "cylinder", "plane": {"origin": [0, corner - 1, 0],
                                                "normal": [0, 1, 0], "x_axis": [1, 0, 0]},
                  "center": [60, 0], "diameter": 6, "height": 62, "operation": "cut",
                  "participants": [body]})
    features = [
        add({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, corner],
             "length": 110, "width": 60, "height": 20, "operation": "new_body"}),
        hole(PLAIN, 5, BLIND),
        add({"type": "thread", "thread": METRIC, "modeled": modelled,
             "faces": [{"body": body, "face": f"F{first + 1}:hole0.wall"}]}),
        hole(TAPPED, 5, BLIND, thread={**METRIC, "modeled": modelled}),
        hole(TAPER, NPT_DRILL, THROUGH, thread=NPT),
        add({"type": "cylinder", "plane": {"origin": [0, 0, 12], "normal": [0, 0, 1],
                                           "x_axis": [1, 0, 0]},
             "center": [CIRCLE[0], corner + CIRCLE[1]], "diameter": 6, "height": 10,
             "operation": "cut", "participants": [body]}),
        *([groove] if grooved else []),
        add({"type": "scale", "bodies": [body], "scale": scale,
             "point": {"type": "fixed", "point": [0, corner, 20]}}),
    ]
    return features + [{"expect": {"feature": f"F{first + k}", "status": "ok"}}
                       for k in range(len(features))]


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
    *[step for one in PLATES for step in plate(*one)],
    {"cmd": "cam_machine_put", "machine": MACHINE},
    {"cmd": "cam_setup_add", "setup": {"machine": "mill"}},
    {"query": {"query": "surface_type_analysis", "faces": [SPLINE_WALL], "triangles": False}},
    {"query": {"query": "threads"}},
    {"query": {"query": "cam_holes", "setup": 1}},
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


def check_hole(found, threads, body, feature, designation, modelled, place, bottom, diameter,
               end):
    """A hole and its thread, or none without a `feature` that gives it."""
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
    if feature is None:
        check(h["thread"] is None, f"a plain hole with a thread: {h}")
        print(f"ok   plain hole at {place}: {diameter} wide, 0 to {bottom}")
        return
    listed = [t for t in threads if t["feature"] == feature and t["body"] == body]
    check(len(listed) == 1, f"the threads of {feature}: {listed}")
    size, thread = listed[0], h["thread"]
    check(size["designation"] == designation and size["modeled"] is modelled,
          f"not {designation}, modelled {modelled}: {size}")
    name = size["designation"] + (f" - {size['class']}" if size.get("class") else "")
    check(thread is not None and thread["designation"] == name
          and thread["modelled"] is size["modeled"]
          and near(thread["major"], size["major_diameter"])
          and near(thread["pitch"], size["pitch"]),
          f"its thread is not the one listed, {size}: {h}")
    print(f"ok   {name} hole at {place}: {diameter} wide, 0 to {bottom}")


def check_place(threads, feature, place, depth, radius):
    """A thread along the whole wall of a hole from the plate's top."""
    t = next(t for t in threads if t["feature"] == feature)
    low, high = sorted((t["start"], t["end"]), key=lambda p: p[2])
    for point, z in ((low, 20 - depth), (high, 20)):
        check(all(near(a, b) for a, b in zip(point, [*place, z])),
              f"not from {20 - depth} to 20 at {place}: {t}")
    check(near(t["radius"], radius), f"not of the radius {radius}: {t}")
    print(f"ok   {t['designation']} listed at {place}")


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    folder = os.path.abspath(options.work)
    os.makedirs(folder, exist_ok=True)
    kinds, threads, found = run(os.path.abspath(options.cli), folder, STEPS)[-3:]

    # (Else no plate has the walls the third is there for.)
    splines = [c["class"] for c in kinds.get("classes", []) if c["spline_faces"] == 1]
    check(splines == ["cylindrical"], f"the grooved plate's wall is no spline cylinder: {kinds}")
    for first, corner, across, along, modelled, _ in PLATES:
        metric, npt = SIZES[first]
        # (A Hole feature's blind hole ends in its 118° drill point.)
        for at, thread, size, cut, depth, diameter, end in [
                (PLAIN, f"F{first + 2}", metric, modelled, 8, 5, "drill_point"),
                (TAPPED, f"F{first + 3}", metric, modelled, 8, M6_BORE, "drill_point"),
                (TAPER, f"F{first + 4}", npt, False, 20, NPT_DRILL, "through"),
                (CIRCLE, None, None, False, 8, 6, "flat")]:
            place = [across * at[0], corner + across * at[1]]
            check_hole(found, threads, f"F{first}.b0", thread, size, cut, place,
                       -depth * along, diameter * across, end)
            if at is PLAIN:
                check_place(threads, thread, place, depth * along, diameter * across / 2)
    check(len(found["holes"]) == 12,
          f"{len(found['holes'])} holes and bosses, not 12: {found['holes']}")
    print("PASS")


if __name__ == "__main__":
    main()
