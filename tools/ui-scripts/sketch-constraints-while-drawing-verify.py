#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Checks the sketches tools/ui-scripts/sketch-constraints-while-drawing.mitcad-ui
captured (mitcad#4341, Add constraints while drawing off) in its work folder,
before.json before anything was drawn and drawn.json after the drawing and
the drags:
- the constraint list is the one before: nothing was added;
- no new point is fixed (the line from the origin did not take a fixed
  origin point);
- the line from the origin has its start where it was dragged, (-10, 5),
  and its end at (-20, 30);
- the line ended on the design line's end shares that end's point;
- the nearly level line's end was dragged up, off level with its start;
- the circle's centre was dragged off the y axis, to (3, -18), its radius
  8 mm as drawn.
Positions that snapped to nothing are compared within a pixel's reach.

Usage: sketch-constraints-while-drawing-verify.py <work folder>
"""
import json
import math
import os
import sys

TOLERANCE = 1e-6
# Clicks and drops that snap to nothing land on the pixel's position (grid
# snapping is off), a few tenths of a millimetre from the scripted value.
PIXEL = 0.6


def near(a, b, tolerance=TOLERANCE):
    return math.hypot(a[0] - b[0], a[1] - b[1]) <= tolerance


def load(folder, name):
    with open(os.path.join(folder, name), encoding="utf-8") as f:
        return json.load(f)


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    before = load(sys.argv[1], "before.json")
    drawn = load(sys.argv[1], "drawn.json")
    good = True

    def fail(text):
        nonlocal good
        print(f"FAIL: {text}")
        good = False

    def strip(constraint):
        return json.dumps({k: v for k, v in constraint.items() if k != "state"}, sort_keys=True)

    was = sorted(strip(c) for c in before.get("constraints", []))
    now = sorted(strip(c) for c in drawn.get("constraints", []))
    if was != now:
        fail(f"the constraints changed: before {was}, after {now}")
    else:
        print(f"ok   no constraint added ({len(now)} as before)")

    old_ids = {e["id"] for e in before["entities"]}
    points = {e["id"]: e for e in drawn["entities"] if e.get("type") == "point"}
    fixed = [p for i, p in points.items() if i not in old_ids and p.get("fixed")]
    if fixed:
        fail(f"new fixed points: {fixed}")
    else:
        print("ok   no new point is fixed")

    def at(point_id):
        return points[point_id]["at"]

    new_lines = [e for e in drawn["entities"] if e.get("type") == "line" and e["id"] not in old_ids]
    old_line = next(e for e in before["entities"] if e.get("type") == "line")
    old_ends = {e["id"]: e for e in before["entities"] if e.get("type") == "point"}
    joined_end = next(i for i in (old_line["start"], old_line["end"]) if near(old_ends[i]["at"], (50.0, -30.0)))

    origin_line = [l for l in new_lines if near(at(l["end"]), (-20.0, 30.0), PIXEL)]
    if len(origin_line) != 1 or not near(at(origin_line[0]["start"]), (-10.0, 5.0), PIXEL):
        fail(f"the line from the origin was not dragged freely: {origin_line}")
    else:
        print("ok   the line from the origin starts where its free start was dragged")

    joined = [l for l in new_lines if near(at(l["start"]), (60.0, 10.0), PIXEL)]
    if len(joined) != 1 or joined[0]["end"] != joined_end:
        fail(f"the line ended on the design line's end does not share its point {joined_end}: {joined}")
    else:
        print(f"ok   the line ended on the design line's end shares {joined_end}")

    level = [l for l in new_lines if near(at(l["start"]), (20.0, 20.0), PIXEL)]
    if len(level) != 1 or at(level[0]["end"])[1] < 24.0:
        fail(f"the nearly level line's end was not dragged off level: {level}")
    else:
        print(f"ok   the nearly level line's end moved freely to {at(level[0]['end'])}")

    circles = [e for e in drawn["entities"] if e.get("type") == "circle" and e["id"] not in old_ids]
    if len(circles) != 1:
        fail(f"{len(circles)} new circles, expected 1")
    else:
        circle = circles[0]
        radius = circle.get("geometry", {}).get("radius")
        if not near(at(circle["center"]), (3.0, -18.0), PIXEL) or radius is None or abs(radius - 8.0) > PIXEL:
            fail(f"the circle's centre was not dragged off the axis: {circle}, centre {at(circle['center'])}")
        else:
            print("ok   the circle's centre moved off the y axis")
    return 0 if good else 1


if __name__ == "__main__":
    sys.exit(main())
