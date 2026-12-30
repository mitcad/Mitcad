#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Checks the sketches step 9 of
tools/ui-scripts/sketch-point-alignment.mitcad-ui captured (mitcad#7599,
GitHub mitcad/Mitcad#2053) in its work folder: each line ends where its
direction crosses the guide and has exactly the constraints the preview
showed, the line's direction and the end's relation to the acquired point,
each once (lines.json); with the end dragged, the line is still level and
the end still plumb with the point (dragged.json).

Usage: sketch-point-alignment-verify.py <work folder>
"""
import json
import math
import os
import sys

TOLERANCE = 1e-6
# What a constraint is and what it holds; its id, state and the rest left out.
KEYS = ("type", "point", "entity", "line", "curve", "a", "b")

# Start point: end (x None: anywhere), the line's direction, the end's
# relations to acquired points.
LINES = {
    "p7": ((40, 30), "horizontal", [("vertical_points", "p8")]),
    "p9": ((50, 70), "vertical", [("horizontal_points", "p10")]),
    "p3": ((40, 70), "horizontal", [("vertical_points", "p4")]),
    "p5": ((60, 40), "vertical", [("horizontal_points", "p6")]),
    "p11": ((80, 30), None, [("horizontal_points", "p7"), ("vertical_points", "p6")]),
    "p12": ((32, 45), "horizontal", []),
    "p13": ((40, 58), "horizontal", [("vertical_points", "p4")]),
    "p14": ((None, 64), "horizontal", []),
    "p15": ((40, 76), None, []),
}


def read(folder, name):
    with open(os.path.join(folder, name), encoding="utf-8") as f:
        sketch = json.load(f)
    points = {e["id"]: e["at"] for e in sketch["entities"] if e.get("type") == "point"}
    lines = {e["start"]: (e["id"], e["end"]) for e in sketch["entities"] if e.get("type") == "line"}
    return points, lines, sketch.get("constraints", [])


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    good = True

    points, lines, constraints = read(sys.argv[1], "lines.json")
    if set(lines) != set(LINES):
        print(f"FAIL: lines from {sorted(lines)}, expected from {sorted(LINES)}")
        return 1
    for start, (place, direction, relations) in LINES.items():
        line, end = lines[start]
        off = [abs(a - b) for a, b in zip(points[end], place) if b is not None]
        if max(off) > TOLERANCE:
            print(f"FAIL: the line from {start} ends at {points[end]}, expected {place}")
            good = False
        want = [{"type": kind, "a": end, "b": point} for kind, point in relations]
        if direction:
            want.append({"type": direction, "line": line})
        held = [{k: v for k, v in c.items() if k in KEYS} for c in constraints]
        got = sorted(json.dumps(c, sort_keys=True) for c in held if line in c.values() or end in c.values())
        want = sorted(json.dumps(c, sort_keys=True) for c in want)
        if got != want:
            print(f"FAIL: the line from {start} has {got}, expected {want}")
            good = False
        else:
            print(f"ok   the line from {start} to {points[end]}: {direction or 'no direction'}, {relations}")

    points, lines, _ = read(sys.argv[1], "dragged.json")
    end = points[lines["p3"][1]]
    level = abs(end[1] - points["p3"][1])
    plumb = abs(end[0] - points["p4"][0])
    if level > TOLERANCE or plumb > TOLERANCE or math.hypot(end[0] - 44, end[1] - 73) > 0.5:
        print(f"FAIL: dragged, the end is at {end}, its start at {points['p3']}, the point at {points['p4']}")
        good = False
    else:
        print(f"ok   dragged to {end}, level with its start and plumb with the point")
    return 0 if good else 1


if __name__ == "__main__":
    sys.exit(main())
