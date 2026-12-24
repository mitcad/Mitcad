#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A pin placed directly in a clevis' hole, on the hole's own mount frame,
with the real kernel (mitcad#6398).

Two designs made by `mitcad-cli run`: a clevis, a fork of two ears with a
hole through both and a `hole` mount frame `pin` in the hole's upper face
(Size 8: 30 high, Size 10: 36 high), and a pin, a cylinder with a `shaft`
frame `outside` at its first end (sizes 6, 8 and 10, lengths 40 and 50).
In a new design the clevis is linked, turned and moved off the origin, and
the pin placed on its frame by the name, the size 6 asked for with By
Diameter:

- the pin of 8 comes in, its frame on the hole's, the ends of its axis on
  the hole's axis, and shares no volume with the clevis;
- the clevis moved and turned, the pin is in its hole; the clevis made one
  size larger, the pin starts at its new face, still without a clash;
- a pin of 10 forced into the hole of 8 shares the ring of the two ears:
  the check that finds nothing above does find a clash;
- a pin mounted by Mount Component's command on the hole's frame, 5 mm
  deep, shares no volume either.

  python3 pin-in-clevis-hole-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def parameter(name, expression):
    return {"cmd": "add_parameter", "name": name, "expression": expression}


def rows(options, parameters, default, table):
    return {"cmd": "set_configurations", "configurations": {
        "options": options, "closed": True, "parameters": parameters, "default": default,
        "rows": [{"name": name, "values": values} for name, values in table]}}


CLEVIS = [
    parameter("Size", "'8'"), parameter("Hole_D", "8 mm"), parameter("H", "30 mm"),
    add({"type": "box", "plane": "xy", "corner": [-20, -15], "length": 40, "width": 30, "height": "H",
         "operation": "new_body"}),
    add({"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": "H / 3"}}),
    # The gap between the ears, open at one side.
    add({"type": "box", "plane": "F2", "corner": [-12, -15], "length": 32, "width": 30, "height": "H / 3",
         "operation": "cut", "participants": ["F1.b0"]}),
    add({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": "Hole_D", "height": "H",
         "operation": "cut", "participants": ["F1.b0"]}),
    add({"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": "H"}}),
    add({"type": "joint_origin", "geometry": "F5",
         "mount": {"name": "pin", "kind": "hole", "diameter": "Hole_D"}}),
    rows(["Size"], ["Hole_D", "H"], "8", [
        ("8", {"Size": "'8'", "Hole_D": "8 mm", "H": "30 mm"}),
        ("10", {"Size": "'10'", "Hole_D": "10 mm", "H": "36 mm"})]),
    {"expect": {"bodies": 1}},
]

PIN = [
    parameter("Size", "'6'"), parameter("Length", "40 mm"), parameter("Pin_D", "6 mm"),
    add({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": "Pin_D", "height": "Length",
         "operation": "new_body"}),
    add({"type": "joint_origin", "geometry": "xy",
         "mount": {"name": "outside", "kind": "shaft", "diameter": "Pin_D"}}),
    rows(["Size", "Length"], ["Pin_D"], "6x40", [
        (f"{d}x{length}", {"Size": f"'{d}'", "Length": f"{length} mm", "Pin_D": f"{d} mm"})
        for d in (6, 8, 10) for length in (40, 50)]),
    {"expect": {"bodies": 1}},
]


def clevis(transform):
    return {"cmd": "insert_component", "path": "clevis.mitcad", "config": "8", "name": "Clevis",
            "transform": transform}


def pin(config, **mount):
    at = {"occurrence": "Clevis:1", "frame": "pin"}
    return {"cmd": "insert_component", "path": "pin.mitcad", "config": config, "name": "Pin",
            "mount": {"at": at, **mount}}


def frame(occurrence, diameter, origin, z_axis):
    """The first mount frame of an occurrence: its diameter and where it is."""
    return {"expect": {"query": {"query": "mount_frames", "occurrence": occurrence},
                       "result": {"frames": [{"diameter": diameter,
                                              "frame": {"origin": origin, "z_axis": z_axis}}]},
                       "tolerance": 1e-6}}


def shared(pairs):
    return {"expect": {"query": {"query": "interference"}, "result": {"bodies": 2, "pairs": pairs},
                       "tolerance": 1e-3}}


# The clevis' z along the design's x, its origin at (100, 50, 7): the hole's
# upper face at x = 130.
TURNED = [[0, 0, 1, 100], [0, 1, 0, 50], [-1, 0, 0, 7]]

SCENES = {
    "placed": [
        clevis(TURNED),
        frame("Clevis:1", 8, [130, 50, 7], [1, 0, 0]),
        pin("6x40", size="by_diameter"),
        frame("Pin:1", 8, [130, 50, 7], [-1, 0, 0]),
        shared([]),
        {"cmd": "set_occurrence_transform", "occurrence": "Clevis:1",
         "transform": [[0, -1, 0, -30], [1, 0, 0, 12], [0, 0, 1, 3]]},
        frame("Pin:1", 8, [-30, 12, 33], [0, 0, -1]),
        shared([]),
        {"cmd": "set_component_parameters", "component": "Clevis", "config": "10", "parameters": {}},
        frame("Clevis:1", 10, [-30, 12, 39], [0, 0, 1]),
        frame("Pin:1", 8, [-30, 12, 39], [0, 0, -1]),
        shared([]),
    ],
    # The ring between the two diameters over the two ears, 10 mm each.
    "forced": [
        clevis(TURNED),
        pin("10x40"),
        shared([{"volume": math.pi / 4.0 * (10.0 ** 2 - 8.0 ** 2) * 20.0}]),
    ],
    "mounted": [
        clevis(TURNED),
        {"cmd": "insert_component", "path": "pin.mitcad", "config": "8x50", "name": "Pin"},
        {"cmd": "build_mount_shaft", "component": "Pin", "hole": {"occurrence": "Clevis:1", "frame": "pin"},
         "depth": 5},
        frame("Pin:1", 8, [125, 50, 7], [-1, 0, 0]),
        shared([]),
    ],
}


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
            sys.exit(f"FAIL: {name} ({done.returncode}):\n{done.stdout}{done.stderr}")
        print(f"ok   {name}")

    run("clevis", CLEVIS, "--save", "clevis.mitcad")
    run("pin", PIN, "--save", "pin.mitcad")
    for name, steps in SCENES.items():
        run(name, steps)
    return 0


if __name__ == "__main__":
    sys.exit(main())
