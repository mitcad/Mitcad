#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Checks the sketches tools/ui-scripts/sketch-shapes-share-points.mitcad-ui
captured (mitcad#4465, shapes drawn on existing points with Add constraints
while drawing off) in its work folder, before.json before anything was drawn
and drawn.json after:
- the rectangle's first corner is the first line's end point (50, -30)
  itself: two new lines end there;
- the polygon's corner is the second line's end point (-20, -20) itself: two
  new lines end there;
- the slot's end arc is centred on the third line's end point (40, 20)
  itself;
- a new free point is at the origin beside the fixed origin point, and only
  one;
- the constraints before are all still there, and the new ones are only
  those that make each shape what it is: none holds a point on another
  point (a Coincident of two points), at a middle, level or plumb with a
  point, and none refers to the lines the shapes were drawn on.

Usage: sketch-shapes-share-points-verify.py <work folder>
"""
import json
import math
import os
import sys

TOLERANCE = 1e-6
# The shapes' own constraints: a rectangle's Horizontal and Vertical sides,
# a polygon's Equal sides with its corners on its construction circle
# (Coincident), a slot's Tangent sides and Equal ends.
SHAPE_TYPES = {"horizontal", "vertical", "equal", "coincident", "tangent"}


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

    old_ids = {e["id"] for e in before["entities"]}
    old_points = {e["id"]: e for e in before["entities"] if e.get("type") == "point"}
    points = {e["id"]: e for e in drawn["entities"] if e.get("type") == "point"}
    old_lines = [e for e in before["entities"] if e.get("type") == "line"]
    old_line_ids = {e["id"] for e in old_lines}
    new_entities = [e for e in drawn["entities"] if e["id"] not in old_ids]
    new_lines = [e for e in new_entities if e.get("type") == "line"]
    new_arcs = [e for e in new_entities if e.get("type") == "arc"]

    def line_end(at):
        """The id of a design line's end point at `at`."""
        for line in old_lines:
            for end in (line["start"], line["end"]):
                if near(old_points[end]["at"], at):
                    return end
        raise SystemExit(f"the design has no line end at {at}")

    for what, at in (("rectangle's corner", (50.0, -30.0)), ("polygon's corner", (-20.0, -20.0))):
        end = line_end(at)
        sides = [l["id"] for l in new_lines if end in (l["start"], l["end"]) and not l.get("construction")]
        if len(sides) != 2:
            fail(f"the {what} is not the line's end {end} at {at}: new lines ending there {sides}")
        else:
            print(f"ok   the {what} is the line's end {end}: {sides[0]} and {sides[1]} end there")

    slot_end = line_end((40.0, 20.0))
    centred = [a["id"] for a in new_arcs if a.get("center") == slot_end]
    if len(centred) != 1:
        fail(f"the slot's end arc is not centred on the line's end {slot_end}: {centred}")
    else:
        print(f"ok   the slot's end arc {centred[0]} is centred on the line's end {slot_end}")

    at_origin = [p for i, p in points.items() if i not in old_ids and near(p["at"], (0.0, 0.0))]
    fixed_origin = [i for i, p in old_points.items() if p.get("fixed") and near(p["at"], (0.0, 0.0))]
    if len(at_origin) != 1 or at_origin[0].get("fixed"):
        fail(f"not one new free point at the origin: {at_origin}")
    elif len(fixed_origin) != 1 or fixed_origin[0] not in points:
        fail(f"the fixed origin point is gone: {fixed_origin}")
    else:
        print(f"ok   {at_origin[0]['id']} is a free point at the origin beside {fixed_origin[0]}")

    def strip(constraint):
        return json.dumps({k: v for k, v in constraint.items() if k != "state"}, sort_keys=True)

    was = {strip(c) for c in before.get("constraints", [])}
    now = drawn.get("constraints", [])
    missing = was - {strip(c) for c in now}
    if missing:
        fail(f"constraints of the design are gone: {sorted(missing)}")
    curves = {e["id"]: e for e in drawn["entities"] if e.get("type") != "point"}
    added = [c for c in now if strip(c) not in was]
    for c in added:
        kind = c.get("type")
        refs = {v for k, v in c.items() if k not in ("type", "state") and isinstance(v, str)}
        entity = c.get("entity")
        if kind not in SHAPE_TYPES:
            fail(f"a {kind} constraint was added: {c}")
        elif refs & old_line_ids:
            fail(f"a constraint refers to a line the shapes were drawn on: {c}")
        elif kind == "coincident" and (entity not in curves or curves[entity].get("type") != "circle"):
            fail(f"a coincident that is not a polygon corner on its circle: {c}")
    if good:
        print(f"ok   {len(added)} new constraints, all of them the shapes' own")
    return 0 if good else 1


if __name__ == "__main__":
    sys.exit(main())
