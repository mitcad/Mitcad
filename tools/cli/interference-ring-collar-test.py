#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The interference check of a ring joined with a collar and a coaxial pin
wider than its eye (mitcad#6097), by the reported script: a torus, a
cylinder joined to it that does not reach the pin, and the pin at each
reported diameter as a body of its own. The check answers the volume the
pin shares with the ring; it answered none. geometry.join_ring_collar has
the cause and the model's Cut and Intersect of the same bodies.

  python3 interference-ring-collar-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

# The torus' two diameters, the collar's diameter and height, the pins'
# diameters over the eye's.
RINGS = {
    "ring-35-10": (35.0, 10.0, 25.0, 8.0, (0.02, 0.1, 0.2, 0.3, 0.5)),
    "ring-28-8": (28.0, 8.0, 20.0, 6.0, (0.02, 0.1, 0.3)),
}


def shared(radius, tube, pin):
    """The volume a pin of radius `pin` shares with the ring about its axis:
    cylindrical shells of the tube, r = radius - tube cos(t)."""
    steps = 4000
    end = math.acos((radius - pin) / tube)
    total = 0.0
    for i in range(steps):
        t = end * (i + 0.5) / steps
        s = tube * math.sin(t)
        total += (radius - tube * math.cos(t)) * 2.0 * s * s
    return 2.0 * math.pi * total * end / steps


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def script(diameter, section, collar, height, overs):
    centre = [0, -(diameter + section) / 2.0]
    eye = diameter - section
    steps = [
        add({"type": "torus", "plane": "xz", "center": centre, "diameter": diameter,
             "section_diameter": section, "operation": "new_body"}),
        add({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": collar, "height": height,
             "operation": "join", "participants": ["F1.b0"]}),
    ]
    for k, over in enumerate(overs):
        pin = f"F{k + 3}.b0"
        volume = shared(diameter / 2.0, section / 2.0, (eye + over) / 2.0)
        steps += [
            add({"type": "cylinder", "plane": "xz", "center": centre, "diameter": eye + over, "height": 50,
                 "symmetric": True, "operation": "new_body"}),
            {"expect": {"query": {"query": "interference", "bodies": ["F1.b0", pin]},
                        "result": {"bodies": 2, "pairs": [{"a": "F1.b0", "b": pin, "volume": volume}]},
                        "tolerance": 1e-4}},
        ]
    return steps


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    for name, ring in RINGS.items():
        with open(os.path.join(args.work, f"{name}.json"), "w", encoding="utf-8") as f:
            json.dump(script(*ring), f, indent=1)
        done = subprocess.run([os.path.abspath(args.cli), "run", f"{name}.json"], cwd=args.work,
                              capture_output=True, text=True, timeout=test_time_scale.limit(60), check=False)
        if done.returncode != 0:
            sys.exit(f"FAIL: {name} ({done.returncode}):\n{done.stdout}{done.stderr}")
        print(f"ok   {name}: every pin's overlap found, {len(ring[4])} diameters")
    return 0


if __name__ == "__main__":
    sys.exit(main())
