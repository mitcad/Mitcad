#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Checks the sketch tools/ui-scripts/sketch-line-snap-alignment.mitcad-ui
captured (mitcad#2771, GitHub mitcad/Mitcad#846) in its work folder: the
line from p1 ends at (30, 22) on c2, held there by a Coincident, with its
Horizontal constraint; the line from p5 ends at (60, 40) on c6 with its
Vertical constraint; the line from p9 ends on c10, held by a Coincident,
with no direction constraint; each new line has exactly these constraints
(none twice), and c2, c6 and c10 are where the design put them.

Usage: sketch-line-snap-alignment-verify.py <work folder>
"""
import json
import math
import os
import sys

TOLERANCE = 1e-6
TARGETS = {
    "c2": ((30.0, 10.0), (30.0, 50.0)),
    "c6": ((40.0, 40.0), (90.0, 40.0)),
    "c10": ((40.0, 60.0), (90.0, 60.5)),
}


# What a constraint is and what it holds; its id, state and the rest left out.
KEYS = ("type", "point", "entity", "line", "curve", "a", "b")


def near(a, b):
    return math.hypot(a[0] - b[0], a[1] - b[1]) <= TOLERANCE


def on_segment(p, a, b):
    ex, ey = b[0] - a[0], b[1] - a[1]
    t = ((p[0] - a[0]) * ex + (p[1] - a[1]) * ey) / (ex * ex + ey * ey)
    foot = (a[0] + ex * t, a[1] + ey * t)
    return -1e-9 <= t <= 1 + 1e-9 and near(p, foot)


def refers(constraint, ids):
    return any(isinstance(constraint.get(k), str) and constraint[k] in ids for k in KEYS if k != "type")


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    path = os.path.join(sys.argv[1], "aligned.json")
    with open(path, encoding="utf-8") as f:
        sketch = json.load(f)
    points = {e["id"]: e["at"] for e in sketch["entities"] if e.get("type") == "point"}
    lines = {e["id"]: (e["start"], e["end"]) for e in sketch["entities"] if e.get("type") == "line"}
    constraints = sketch.get("constraints", [])
    good = True

    for target, (a, b) in TARGETS.items():
        ends = lines.get(target)
        if ends is None or not (near(points[ends[0]], a) and near(points[ends[1]], b)):
            print(f"FAIL: {target} moved or is missing: {ends and (points[ends[0]], points[ends[1]])}")
            good = False
    if good:
        print("ok   the lines snapped onto are where they were")

    # start point, target, expected end (None: anywhere on the target), direction
    cases = [
        ("p1", "c2", (30.0, 22.0), "horizontal"),
        ("p5", "c6", (60.0, 40.0), "vertical"),
        ("p9", "c10", None, None),
    ]
    for start, target, end_at, direction in cases:
        found = [(i, s, e) for i, (s, e) in lines.items() if s == start and i not in TARGETS]
        if len(found) != 1:
            print(f"FAIL: {len(found)} new lines from {start}, expected 1")
            good = False
            continue
        line, _, end = found[0]
        at = points[end]
        a, b = TARGETS[target]
        if end_at is not None and not near(at, end_at):
            print(f"FAIL: the line from {start} ends at {at}, expected {end_at}")
            good = False
        elif not on_segment(at, a, b):
            print(f"FAIL: the line from {start} ends at {at}, off {target}")
            good = False
        own = [c for c in constraints if refers(c, {line, end})]
        expected = [{"type": "coincident", "point": end, "entity": target}]
        if direction:
            expected.append({"type": direction, "line": line})
        got = sorted(json.dumps({k: v for k, v in c.items() if k in KEYS}, sort_keys=True) for c in own)
        want = sorted(json.dumps(c, sort_keys=True) for c in expected)
        if got != want:
            print(f"FAIL: the line from {start}: constraints {got}, expected {want}")
            good = False
        else:
            print(f"ok   the line from {start} ends at {at} on {target}: {', '.join(want)}")
    return 0 if good else 1


if __name__ == "__main__":
    sys.exit(main())
