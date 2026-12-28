#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The mount frame that fits the place picked, with the real kernel
(mitcad#7310).

A fitting (tools/ui-scripts/mount-frame-choice-fitting.json) has a press end
`end_a` for a pipe first and an outside threaded end `end_b` second, in the
sizes 22 x 3/4, 22 x 1 and 28 x 1. In a design with another fitting's end,
a collar of 42 mm tapped G 1, and a pipe of 22 mm
(tools/ui-scripts/mount-frame-choice.json, both without mount frames) it is
placed with `frame_choice` `fit`, as 22 x 3/4 to begin with:

- by a pick on the collar's outer edge the threaded end goes into the
  thread, in the size G 1 for the same pipe: the same on the collar's outer
  round face, its flat ring and the thread's own rim. Its shoulder stands
  the gap of 3 mm off the rim, the axes are one, and the bodies overlap in
  the threads alone;
- by a pick on the pipe's outer edge the press end goes onto the pipe, down
  to the bore's floor, and nothing overlaps;
- with the collar's thread modeled the threaded end is still the one taken;
- without `frame_choice` the first frame is used, as before.

  python3 mount-frame-choice-test.py --cli <mitcad-cli> --scripts <tools/ui-scripts> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys

import test_time_scale


def picked(occurrence, body, geometry):
    """A pick seen from above."""
    return {"at": {"occurrence": occurrence, "geometry": {"body": body, **geometry}, "toward": [0, 0, 1]}}


OUTER_EDGE = picked("Elbow:1", "F1.b0", {"edge": "E{F2:side0|F2:top}"})
COLLAR = {
    "the collar's outer edge": OUTER_EDGE,
    "its outer round face": picked("Elbow:1", "F1.b0", {"face": "F2:side0"}),
    "its flat ring": picked("Elbow:1", "F1.b0", {"face": "F2:top"}),
    "the thread's rim": picked("Elbow:1", "F1.b0", {"edge": "E{F2:top|F3:hole0.wall}"}),
}
PIPE = picked("Pipe:1", "F4.b0", {"edge": "E{F4:side0|F4:top}"})
FITTING = {"path": "fitting.mitcad", "config": "22 x 3/4"}


def fit(mount):
    return {**mount, "frame_choice": "fit", "size": "by_hole"}


def shown(mount, result):
    """What `mount_preview` answers."""
    return {"expect": {"query": {"query": "mount_preview", **FITTING, "mount": mount},
                       "result": {"problems": [], **result}, "tolerance": 1e-6}}


def placed(mount):
    return {"cmd": "insert_component", "name": "Fitting", **FITTING, "mount": fit(mount)}


def frames(end_a, end_b):
    """The origins of the fitting's two ends and the way end_a opens."""
    def end(name, origin, up):
        return {"name": name, "frame": {"origin": origin, "z_axis": [0, 0, up]}}

    return {"expect": {"query": {"query": "mount_frames", "occurrence": "Fitting:1"},
                       "result": {"frames": [end("end_a", *end_a), end("end_b", *end_b)]}, "tolerance": 1e-6}}


def joint(**more):
    return {"expect": {"query": {"query": "joints"},
                       "result": {"joints": [{"kind": "rigid", "solved": True, **more}]}, "tolerance": 1e-6}}


def overlaps(pairs):
    return {"expect": {"query": {"query": "interference"}, "result": {"pairs": pairs}, "tolerance": 1e-3}}


BY_THREAD = {"frame": "end_b", "frame_choice": {"by": "thread", "thread": "G 1"},
             "size": {"by": "thread", "config": "22 x 1", "options": {"Thread": "1"}}}
BY_DIAMETER = {"frame": "end_a", "frame_choice": {"by": "diameter", "diameter": 22}}

INTO_THE_THREAD = [
    *(shown(fit(mount), BY_THREAD) for mount in COLLAR.values()),
    # Not asked to choose: the first frame, on what was picked.
    shown(OUTER_EDGE, {"frame": "end_a"}),
    placed(OUTER_EDGE),
    # The rim is at z = 25 and the shoulder 3 above it: the free end 19
    # below the shoulder, the bore's floor 10 above it.
    frames(([-60, 0, 38], 1), ([-60, 0, 9], -1)),
    joint(threads={"gap": 3, "default_gap": 3, "notes": []}),
    overlaps([{"kind": "thread", "remaining_volume": 0}]),
]
ONTO_THE_PIPE = [
    shown(fit(PIPE), BY_DIAMETER),
    placed(PIPE),
    # The pipe's end, at z = 40, on the bore's floor; the other end is 25
    # from that (the size stays 22 x 3/4).
    frames(([60, 0, 40], -1), ([60, 0, 65], 1)),
    joint(),
    overlaps([]),
]


def modeled(steps):
    """The design with the collar's thread cut into it."""
    steps = json.loads(json.dumps(steps))
    holes = [step["def"] for step in steps if step.get("def", {}).get("type") == "hole"]
    if len(holes) != 1:
        sys.exit("FAIL: the design has one hole")
    holes[0]["thread"]["modeled"] = True
    return steps


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--scripts", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    cli = os.path.abspath(args.cli)
    os.makedirs(args.work, exist_ok=True)

    def script(name):
        with open(os.path.join(args.scripts, f"{name}.json"), encoding="utf-8") as f:
            return json.load(f)

    def run(name, steps, *more):
        with open(os.path.join(args.work, f"{name}.json"), "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        done = subprocess.run([cli, "run", f"{name}.json", *more], cwd=args.work, capture_output=True, text=True,
                              timeout=test_time_scale.limit(60), check=False)
        if done.returncode != 0:
            sys.exit(f"FAIL: {name} ({done.returncode}):\n{done.stdout}{done.stderr}")
        print(f"ok   {name}")

    run("fitting", script("mount-frame-choice-fitting"), "--save", "fitting.mitcad")
    design = script("mount-frame-choice")
    run("into-the-thread", [*design, *INTO_THE_THREAD])
    run("onto-the-pipe", [*design, *ONTO_THE_PIPE])
    run("into-a-modeled-thread", [*modeled(design), shown(fit(OUTER_EDGE), BY_THREAD)])
    return 0


if __name__ == "__main__":
    sys.exit(main())
