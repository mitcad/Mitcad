#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""CAM takes the threads of a setup's bodies as the design has them, on the
real kernel (mitcad#7221).

A job design with a plate of its own tapped M10x1.5, a linked plate tapped
M8x1.25 and a part made with options tapped M6x1. The hole is feature F2 in
each of the three designs, so a thread looked up by the feature's number
would be the job's M10 in all of them. Make Hole Operations plans a tap drill
and a tap for each, the plan is added and generated, and the program drills
and taps each hole with its own: `G33.1` once at each pitch.

A second design with Thread features: a modelled M10x1.5 on a boss and one in
a bore, and the body patterned at 50 %, whose holes and bosses are M5x0.8
with a cosmetic thread. `cam_holes` finds each, and Thread Milling has the
thread of the wall picked.

A third with a shaft on a lathe, 30 mm of its end threaded M20x1.5, modelled
and left-handed: `cam_turn_face` gives the thread's own ends, diameter and
hand.

  python3 cam-model-threads-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys

import test_time_scale

CLOSE = 1e-3  # mm


def check(what, condition, told):
    if not condition:
        sys.exit(f"FAIL: {what}: {json.dumps(told, indent=1) if not isinstance(told, str) else told}")


def add(uid, definition):
    return {"cmd": "add_feature", "uid": uid, "def": definition}


def plane(z):
    return {"type": "fixed", "origin": [0, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}


def plate(diameter, designation, length=40):
    """F1: a plate 12 mm thick; F2: a hole through its middle, tapped."""
    return [add("F1", {"type": "box", "plane": plane(0), "corner": [0, 0], "length": length, "width": 40,
                       "height": 12, "operation": "new_body"}),
            add("F2", {"type": "hole", "diameter": diameter, "extent": {"type": "through_all"},
                       "placement": {"type": "face", "body": "F1.b0", "face": "F1:top", "points": [[20, 20, 12]]},
                       "thread": {"designation": designation, "class": "6H"}})]


def cut(rpm):
    return {"spindle_rpm": rpm, "feed": 200, "plunge_feed": 100}


def drill(number, diameter):
    return {"number": number, "name": f"{diameter} mm drill", "shape": {"kind": "drill", "point_angle": 118},
            "diameter": diameter, "flute_length": 60, "length": 80, "cutting": cut(1000)}


def tap(number, diameter, pitch):
    return {"number": number, "name": f"M{diameter} tap", "shape": {"kind": "tap", "pitch": pitch},
            "diameter": diameter, "flute_length": 40, "length": 80, "cutting": cut(400)}


MILL = {"cmd": "cam_machine_put", "machine": {
    "id": "mill",
    "machine": {"name": "Mill", "controller": "linuxcnc",
                "travel": {"min": [0, 0, -300], "max": [600, 400, 0]},
                "spindle": {"min_rpm": 50, "max_rpm": 12000, "spin_up_seconds": 1, "nose_diameter": 50,
                            "nose_length": 80},
                "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}},
    "tools": {"tools": [
        drill(1, 8.5), drill(2, 6.8), drill(3, 5.0), tap(4, 10, 1.5), tap(5, 8, 1.25), tap(6, 6, 1.0),
        {"number": 7, "name": "Thread mill", "shape": {"kind": "thread_mill", "angle": 60}, "diameter": 7,
         "shank_diameter": 5, "flute_length": 2, "length": 45, "cutting": cut(5000)}]}}}

LATHE = {"cmd": "cam_machine_put", "machine": {
    "id": "lathe",
    "machine": {"name": "Lathe", "controller": "fanuc_turning",
                "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
                "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                "max_feed": 5000, "rapid_feed": 20000,
                "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}},
    "tools": {"tools": [{"number": 1, "name": "Thread", "shape": {"kind": "threading", "angle": 60},
                         "diameter": 16, "flute_length": 3, "length": 30}]}}}


class Runner:
    def __init__(self, cli, work):
        self.cli = os.path.abspath(cli)
        self.work = os.path.abspath(work)

    def run(self, name, steps, queries=(), design=None):
        """The answers of `queries` after `steps`, on the saved `design` when
        given; what they made is saved as `<name>.mitcad`."""
        args = [self.cli, "run", self.write(f"{name}.json", steps)]
        if design:
            args += ["--open", design]
        for i, query in enumerate(queries):
            args += ["--query", self.write(f"{name}-query{i}.json", query), f"{name}-answer{i}.json"]
        args += ["--save", f"{name}.mitcad"]
        done = subprocess.run(args, cwd=self.work, capture_output=True, text=True,
                              timeout=test_time_scale.limit(120), check=False)
        check(name, done.returncode == 0, f"{done.returncode}\n{done.stdout[-3000:]}{done.stderr[-3000:]}")
        answers = []
        for i in range(len(queries)):
            with open(os.path.join(self.work, f"{name}-answer{i}.json"), encoding="utf-8") as f:
                answers.append(json.load(f))
        return answers

    def write(self, name, value):
        with open(os.path.join(self.work, name), "w", encoding="utf-8", newline="\n") as f:
            json.dump(value, f, indent=1)
        return name


# The work's X of each hole, with its thread, tap drill's tool and tap.
HOLES = ((20, "M10x1.5 - 6H", 1, 4, "K1.5"), (80, "M8x1.25 - 6H", 2, 5, "K1.25"), (140, "M6x1 - 6H", 3, 6, "K1"))


def check_job(run):
    run.run("plate", plate(6.8, "M8x1.25"))
    # Made with options: its length is one.
    run.run("part", [{"cmd": "add_parameter", "name": "Length", "expression": "40 mm", "min": "30 mm",
                      "max": "60 mm", "step": "5 mm"}] + plate(5.0, "M6x1", "Length"))
    job = plate(8.5, "M10x1.5") + [
        {"cmd": "insert_component", "path": "plate.mitcad", "link": True, "transform": {"translation": [60, 0, 0]}},
        {"cmd": "insert_component", "path": "part.mitcad", "link": True, "parameters": {"Length": "45 mm"},
         "transform": {"translation": [120, 0, 0]}},
        MILL, {"cmd": "cam_setup_add", "setup": {"machine": "mill", "stock": {"kind": "around_bodies"}}}]
    found, plan = run.run("job", job, [{"query": "cam_holes", "setup": 1},
                                       {"query": "cam_hole_plan", "setup": 1, "spot": False}])
    threads = {round(hole["center"][0]): (hole["thread"] or {}).get("designation") for hole in found["holes"]}
    check("each hole has its own design's thread", threads == {x: words for x, words, *_ in HOLES}, found["holes"])
    planned = {(op["name"].split(" (")[0], op["tool"]) for op in plan["operations"]}
    wanted = {(f"Drill {words}", bit) for _, words, bit, _, _ in HOLES}
    wanted |= {(f"Tap {words}", tool) for _, words, _, tool, _ in HOLES}
    check("the plan's operations", planned == wanted and not plan["tools"], plan)

    steps = [{"cmd": "cam_operation_add", "setup": 1, "operation": op} for op in plan["operations"]]
    steps.append({"cmd": "cam_generate", "setup": 1})
    listed, posted, sheet = run.run("made", steps, [{"query": "cam_operations", "setup": 1},
                                             {"query": "cam_post", "setup": 1},
                                             {"query": "cam_setup_sheet", "setup": 1}], "job.mitcad")
    states = {op["name"]: (op["state"], op.get("error")) for op in listed["operations"]}
    check("generated", len(states) == 6 and all(s == ("up_to_date", None) for s in states.values()), states)
    text = posted["text"]
    taps = [line for line in text.splitlines() if "G33.1" in line]
    pitches = sorted(line.split()[-1] for line in taps)
    check("a tap at each hole's pitch", pitches == sorted(pitch for *_, pitch in HOLES), text)
    check("no warning", "warnings" not in posted, posted.get("warnings"))
    for _, thread, *_ in HOLES:
        check(f"{thread} on the setup sheet", f"<br>{thread}" in sheet["html"], sheet["html"])
    print("ok   a job's own, linked and optioned holes: each its tap drill and its tap")


def thread_feature(uid, face, designation, thread_class, modeled, **more):
    return add(uid, {"type": "thread", "faces": [{"body": "F1.b0", "face": face}], "modeled": modeled,
                     "thread": {"designation": designation, "class": thread_class}, **more})


def check_features(run):
    """A block with a boss and a bore, threaded by Thread features."""
    block = [add("F1", {"type": "box", "plane": plane(0), "corner": [0, 0], "length": 60, "width": 40,
                        "height": 20, "operation": "new_body"}),
             add("F2", {"type": "cylinder", "plane": plane(20), "center": [15, 20], "diameter": 10, "height": 15,
                        "operation": "join", "participants": ["F1.b0"]}),
             add("F3", {"type": "cylinder", "plane": plane(-1), "center": [45, 20], "diameter": 8.376, "height": 22,
                        "operation": "cut", "participants": ["F1.b0"]})]
    setup = [MILL, {"cmd": "cam_setup_add", "setup": {"machine": "mill", "stock": {"kind": "around_bodies"}}}]

    def found(name, modeled, more=()):
        steps = block + [thread_feature("F4", "F2:side0", "M10x1.5", "6g", modeled, length=10),
                         thread_feature("F5", "F3:side0", "M10x1.5", "6H", modeled)] + list(more) + setup
        (answer,) = run.run(name, steps, [{"query": "cam_holes", "setup": 1}])
        return answer["holes"]

    for name, modeled in (("cosmetic", False), ("modelled", True)):
        half = [] if modeled else [add("F6", {
            "type": "rectangular_pattern", "objects": {"type": "bodies", "bodies": ["F1.b0"]},
            "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 2, "distance": 100},
            "distance_type": "spacing", "scale": 0.5, "scale_center": {"type": "origin"}})]
        holes = found(name, modeled, half)
        has = sorted((h["kind"], round(h["diameter"], 3), h["thread"] and h["thread"]["designation"]) for h in holes)
        wanted = [("boss", 10.0, "M10x1.5 - 6g"), ("hole", 8.376, "M10x1.5 - 6H")]
        if half:
            wanted += [("boss", 5.0, "M5x0.8 - 6g"), ("hole", 4.188, "M5x0.8 - 6H")]
        check(f"the {name} threads", has == sorted(wanted), holes)
        check(f"the {name} threads are told so", all(h["thread"]["modelled"] is modeled for h in holes), holes)
        # Thread Milling takes the thread of the wall picked.
        picks = {h["kind"]: h["faces"][0] for h in holes if h["body"] == "F1.b0"}
        asked = [{"query": "cam_operation_auto", "setup": 1, "changes": {
            "kind": {"type": "thread_mill", "already_drilled": True}, "tool": 7,
            "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": picks[kind]}}]}} for kind in ("boss", "hole")]
        boss, hole = run.run(f"{name}-milled", [], asked, f"{name}.mitcad")
        for what, answer, words, inside in (("boss", boss, "M10x1.5 - 6g", False),
                                            ("hole", hole, "M10x1.5 - 6H", True)):
            told = answer["values"].get("thread_name", {})
            check(f"the {name} {what}'s own thread", (told.get("value"), told.get("inside")) == (words, inside), answer)
    print("ok   Thread features, modelled and cosmetic, and a copy at half the size")


def check_shaft(run):
    shaft = [add("F1", {"type": "cylinder", "plane": plane(0), "center": [0, 0], "diameter": 20, "height": 50,
                        "operation": "new_body"}),
             add("F2", {"type": "thread", "faces": [{"body": "F1.b0", "face": "F1:side0"}], "modeled": True,
                        "length": 30, "thread": {"designation": "M20x1.5", "class": "6g", "right_handed": False}}),
             LATHE, {"cmd": "cam_setup_add", "setup": {"machine": "lathe"}}]
    (faces,) = run.run("shaft", shaft, [{"query": "threads"}])
    check("the shaft's thread", len(faces) == 1 and faces[0]["modeled"], faces)
    (answer,) = run.run("shaft-face", [], [{"query": "cam_turn_face", "setup": 1, "input": {
        "kind": "face", "body": "F1.b0", "face": "F1:side0"}}], "shaft.mitcad")
    thread = answer.get("thread", {})
    check("the shaft's size and hand", (thread.get("designation"), thread.get("hand"), thread.get("inside")) ==
          ("M20x1.5", "left", False), answer)
    check("the thread's own ends", abs(thread["z_start"] - thread["z_end"] - 30) < CLOSE and
          abs(thread["diameter"] - 20) < CLOSE and abs(answer["z_start"] - thread["z_start"]) < CLOSE, answer)
    print("ok   a shaft's modelled thread along its own length")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    run = Runner(args.cli, args.work)
    check_job(run)
    check_features(run)
    check_shaft(run)


if __name__ == "__main__":
    main()
