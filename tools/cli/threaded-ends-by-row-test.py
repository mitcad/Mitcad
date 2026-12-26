#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Threaded ends whose values come from the rows of their parts' tables,
with the real kernel (mitcad#6756).

Two designs made by `mitcad-cli run`, each a table of two sizes that gives
the thread, its usable length, where its shoulder or rim is and its gap:

- a plug, a collar with a threaded end below it. The thread of its
  connection point is read from its thread features, one per size, the
  other suppressed: a taper `R 1/2` cut as a cone, and a parallel `G 3/4`;
- a socket, a block with a tapped hole per size (`Rp 1/2`, `Rp 3/4`), whose
  connection point names its thread by a column of the table.

In a new design the socket is linked, turned and moved off the origin, and
the plug placed on its connection point:

- `mount_frames` gives the four values of each part's row, and the other
  row's after its size is changed;
- the shoulder stands off the rim by the plug's gap, that of its new row
  after the change, and the joint says so while only one has changed size;
- at that depth the two bodies overlap in the threads' ring alone: a
  threaded joint and no interference, for the taper and the parallel one.

  python3 threaded-ends-by-row-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import re
import subprocess
import sys

import test_time_scale


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def parameter(name, expression):
    return {"cmd": "add_parameter", "name": name, "expression": expression}


def suppressed_when(uid, expression):
    return {"cmd": "suppress_feature", "uid": uid, "expression": expression}


def table(parameters, sizes):
    return {"cmd": "set_configurations", "configurations": {
        "options": ["Size"], "closed": True, "parameters": parameters, "default": "1/2",
        "rows": [{"name": size, "values": {"Size": f"'{size}'", **values}} for size, values in sizes.items()]}}


PLUG = [
    parameter("Size", "'1/2'"), parameter("D", "22 mm"), parameter("Usable", "12 mm"),
    parameter("Shoulder", "-13 mm"), parameter("Gap", "2 mm"),
    # The collar, its lower side the shoulder; the end below it.
    add({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 36, "height": 8,
         "operation": "new_body"}),
    add({"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": "Shoulder"}}),
    add({"type": "cylinder", "plane": "F2", "center": [0, 0], "diameter": "D", "height": "-Shoulder",
         "operation": "join", "participants": ["F1.b0"]}),
    add({"type": "thread", "faces": [{"body": "F1.b0", "face": "F3:side0"}],
         "thread": {"standard": "whitworth", "designation": "G 3/4", "class": "A"}}),
    suppressed_when("F4", "Size == '1/2'"),
    add({"type": "thread", "faces": [{"body": "F1.b0", "face": "F3:side0"}],
         "thread": {"standard": "iso_taper", "designation": "R 1/2", "class": "Standard"}, "taper": True}),
    suppressed_when("F5", "Size == '3/4'"),
    # At the free end, its z out of the part.
    add({"type": "joint_origin", "geometry": "F2", "flip": True,
         "mount": {"name": "end", "kind": "shaft", "thread": {
             "side": "outside", "features": ["F4", "F5"], "length": "Usable", "shoulder": "Shoulder",
             "gap": "Gap"}}}),
    table(["D", "Usable", "Shoulder", "Gap"], {
        "1/2": {"D": "22 mm", "Usable": "12 mm", "Shoulder": "-13 mm", "Gap": "2 mm"},
        "3/4": {"D": "26.441 mm", "Usable": "14 mm", "Shoulder": "-15 mm", "Gap": "3 mm"}}),
    {"expect": {"bodies": 1}},
]


def tapped(designation):
    return add({"type": "hole", "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                                              "points": [[0, 0, 25]]},
                "diameter": 10, "extent": {"type": "distance", "depth": "Rim"},
                "thread": {"standard": "iso_parallel", "designation": designation, "class": "Standard"}})


SOCKET = [
    parameter("Size", "'1/2'"), parameter("Thread", "'Rp 1/2'"), parameter("Usable", "14 mm"),
    parameter("Rim", "15 mm"), parameter("Gap", "1 mm"),
    add({"type": "box", "plane": "xy", "corner": [-25, -25], "length": 50, "width": 50, "height": 25,
         "operation": "new_body"}),
    tapped("Rp 1/2"), suppressed_when("F2", "Size == '3/4'"),
    tapped("Rp 3/4"), suppressed_when("F3", "Size == '1/2'"),
    # At the thread's end in the hole, its z out of the part.
    add({"type": "joint_origin", "geometry": "xy", "offset": "25 mm - Rim",
         "mount": {"name": "port", "kind": "hole", "thread": {
             "side": "inside", "designation": "Thread", "length": "Usable", "rim": "Rim", "gap": "Gap"}}}),
    table(["Thread", "Usable", "Rim", "Gap"], {
        "1/2": {"Thread": "'Rp 1/2'", "Usable": "14 mm", "Rim": "15 mm", "Gap": "1 mm"},
        "3/4": {"Thread": "'Rp 3/4'", "Usable": "16 mm", "Rim": "17 mm", "Gap": "4 mm"}}),
    {"expect": {"bodies": 1}},
]


def end(occurrence, thread):
    """The threaded end of an occurrence's first connection point."""
    return {"expect": {"query": {"query": "mount_frames", "occurrence": occurrence},
                       "result": {"frames": [{"thread": thread}]}, "tolerance": 1e-6}}


def stands(gap, notes):
    """The joint: the shoulder off the rim by the gap, and what it tells."""
    return {"expect": {"query": {"query": "joints"},
                       "result": {"joints": [{"solved": True, "threads": {
                           "gap": gap, "default_gap": gap, "open": gap,
                           "notes": [{"note": note} for note in notes]}}]},
                       "tolerance": 1e-6}}


THREADED_JOINT = {"expect": {"query": {"query": "interference"},
                             "result": {"bodies": 2, "pairs": [{"kind": "thread", "remaining_volume": 0}]},
                             "tolerance": 1e-3}}


def resize(component):
    return {"cmd": "set_component_parameters", "component": component, "config": "3/4", "parameters": {}}


ASSEMBLY = [
    {"cmd": "insert_component", "path": "socket.mitcad", "config": "1/2", "name": "Socket",
     "transform": [[0, 0, 1, 100], [0, 1, 0, 50], [-1, 0, 0, 7]]},
    end("Socket:1", {"side": "inside", "designation": "Rp 1/2", "length": 14, "rim": 15, "gap": 1}),
    {"cmd": "insert_component", "path": "plug.mitcad", "config": "1/2", "name": "Plug",
     "mount": {"at": {"occurrence": "Socket:1", "frame": "port"}}},
    end("Plug:1", {"side": "outside", "designation": "R 1/2", "length": 12, "shoulder": -13, "gap": 2}),
    stands(2, []),
    THREADED_JOINT,
    # The plug alone in the other size, then both.
    resize("Plug"),
    end("Plug:1", {"side": "outside", "designation": "G 3/4", "length": 14, "shoulder": -15, "gap": 3}),
    stands(3, ["size"]),
    resize("Socket"),
    end("Socket:1", {"side": "inside", "designation": "Rp 3/4", "length": 16, "rim": 17, "gap": 4}),
    stands(3, []),
    THREADED_JOINT,
]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    cli = os.path.abspath(args.cli)
    os.makedirs(args.work, exist_ok=True)

    def run(name, steps, *more):
        with open(os.path.join(args.work, f"{name}.json"), "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        done = subprocess.run([cli, "run", f"{name}.json", *more], cwd=args.work, capture_output=True,
                              text=True, timeout=test_time_scale.limit(60), check=False)
        if done.returncode != 0:
            sys.exit(f"FAIL: {name} ({done.returncode}):\n{done.stdout}{done.stderr}{told(name, steps, done.stderr)}")
        print(f"ok   {name}")

    def told(name, steps, error):
        """The whole answer of the query a failed expectation asked, after
        the steps before it: an expectation names its first difference
        alone."""
        at = re.search(r"steps\[(\d+)\]", error)
        failed = steps[int(at.group(1))].get("expect", {}) if at else {}
        if "query" not in failed:
            return ""
        for part, value in (("steps", steps[:int(at.group(1))]), ("query", failed["query"])):
            with open(os.path.join(args.work, f"{name}-failed-{part}.json"), "w", encoding="utf-8") as f:
                json.dump(value, f)
        answer = f"{name}-failed-answer.json"
        done = subprocess.run([cli, "run", f"{name}-failed-steps.json", "--query", f"{name}-failed-query.json",
                               answer], cwd=args.work, capture_output=True, text=True,
                              timeout=test_time_scale.limit(30), check=False)
        if done.returncode != 0:
            return f"(no answer: {done.stderr})\n"
        with open(os.path.join(args.work, answer), encoding="utf-8") as f:
            return f"The answer: {f.read()}\n"

    run("plug", PLUG, "--save", "plug.mitcad")
    run("socket", SOCKET, "--save", "socket.mitcad")
    run("assembly", ASSEMBLY)
    return 0


if __name__ == "__main__":
    sys.exit(main())
