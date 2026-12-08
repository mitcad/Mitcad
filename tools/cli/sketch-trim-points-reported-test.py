# SPDX-License-Identifier: MIT
"""Trim and Break at lone points on a circle, on the reported design of
MitCad Cloud report #1325 (mitcad#3748, after mitcad#3681; never
committed).

The design is the reporter's in `cloud-1325/` under MITCAD_MITCAD_REPORTED,
copied into the work folder: the one design there whose Sketch2 holds a
circle of diameter 80 with two lone points lying on it, at its left and its
right, level with its centre. The report: Trim over the circle's top half previewed the top half
between the two points and removed the whole circle (the log's clicks at
(-10.605119, 38.568529) and (19.31789, 35.025978)).

The checks, each by mitcad-cli run on the design (sketch.trim and
sketch.break as the Trim and Break tools send them), on the design saved
after the command:

- Trim at either of the report's clicks removes exactly the top half: the
  circle is now an arc about the same centre from the left point round
  below to the right one, its ends those two points, no longer held on it
  by a point-on-curve; no other curve is made and no point moves;
- Break at the first click splits the circle there: the circle keeps the
  bottom half from the left point to the right one, and one new arc about
  the same centre takes the top half from the right point to the left one.

Skipped when the folder or the design is not there.

  python3 sketch-trim-points-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, feature, find_design, load, run, value

FOLDER = "cloud-1325"
SKIP = "sketch trim points reported: skipped"

CLICKS = [[-10.605119, 38.568529], [19.31789, 35.025978]]
RADIUS = 40.0  # mm
ON = 1e-6  # mm
CURVES = {"line", "arc", "circle", "ellipse", "elliptical_arc", "spline", "fitted_spline",
          "conic"}


def lone_points(design, sketch, circle):
    """The points lying on `circle` that are no curve's end or centre."""
    used = set()
    for e in sketch.get("entities", []):
        for key in ("start", "end", "center"):
            if isinstance(e.get(key), str):
                used.add(e[key])
    entities = {e["id"]: e for e in sketch.get("entities", [])}
    center = entities.get(circle["center"], {}).get("at")
    if center is None:
        return []
    radius = value(design, circle["radius"])
    return sorted(p for p, q in points(sketch).items()
                  if p not in used and abs(math.dist(q, center) - radius) <= ON)


def the_circle(design):
    """Sketch2, its circle with the two lone points, the circle's centre
    and the points left and right."""
    sketch = feature(design, "Sketch2")
    entities = {e["id"]: e for e in sketch.get("entities", [])}
    found = []
    for e in sketch.get("entities", []):
        if e.get("type") == "circle":
            on = lone_points(design, sketch, e)
            if len(on) == 2:
                found.append((e, on))
    check(len(found) == 1, f"Sketch2 has {len(found)} circles with two lone points on them, not 1")
    circle, on = found[0]
    check(abs(value(design, circle["radius"]) - RADIUS) <= 1e-9,
          f"the circle's radius is {circle['radius']}, not {RADIUS}")
    center = entities[circle["center"]]["at"]
    at = {p: entities[p]["at"] for p in on}
    left, right = sorted(on, key=lambda p: at[p][0])
    for p in (left, right):
        check(abs(at[p][1] - center[1]) <= ON, f"{p} at {at[p]} is not level with the centre")
    return sketch, circle, center, left, right


def curves(sketch):
    return {e["id"]: e for e in sketch.get("entities", []) if e.get("type") in CURVES}


def points(sketch):
    return {e["id"]: e["at"] for e in sketch.get("entities", [])
            if e.get("type") == "point" and "at" in e}


def held_on(sketch, point, curve):
    return any(c.get("type") == "coincident" and c.get("point") == point
               and c.get("entity") == curve for c in sketch.get("constraints", []))


def arc(case, entity, center, start, end):
    check(entity.get("type") == "arc" and entity.get("center") == center
          and entity.get("start") == start and entity.get("end") == end,
          f"{case}: {entity.get('id')} is {entity}, not an arc about {center} from {start} to {end}")


def after(cli, work, case, design, command):
    """Sketch2 in the design saved after `command`."""
    saved = os.path.join(work, f"{case}.mitcad")
    run(cli, work, case, design,
        [command, {"expect": {"feature": "Sketch2", "status": "ok"}}], save=saved)
    return feature(load(saved), "Sketch2")


def unmoved(case, before, sketch):
    now = points(sketch)
    for p, q in points(before).items():
        check(p in now and math.dist(now[p], q) <= ON, f"{case}: {p} moved or went: {q} -> "
                                                       f"{now.get(p)}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)

    def wanted(design):
        sketches = [f for f in design.get("features", []) if f.get("name") == "Sketch2"]
        return len(sketches) == 1 and any(e.get("type") == "circle"
                                          for e in sketches[0].get("entities", []))

    design = find_design(work, FOLDER, SKIP, wanted=wanted)
    if design is None:
        return 0
    stored = load(design)
    sketch, circle, center, left, right = the_circle(stored)
    uid, cid = sketch["uid"], circle["id"]
    for click in CLICKS:
        angle = math.degrees(math.atan2(click[1] - center[1], click[0] - center[0]))
        check(0.0 < angle < 180.0, f"the click {click} is not over the top half")

    # Trim at either click: the top half goes.
    for number, click in enumerate(CLICKS, 1):
        case = f"trim-{number}"
        now = after(options.cli, work, case, design,
                    {"cmd": "sketch.trim", "sketch": uid, "curve": cid, "at": click})
        made = curves(now)
        check(cid in made, f"{case}: the circle {cid} was deleted")
        arc(case, made[cid], circle["center"], left, right)
        check(sorted(made) == sorted(curves(sketch)),
              f"{case}: the curves are {sorted(made)}, not {sorted(curves(sketch))}")
        for p in (left, right):
            check(not held_on(now, p, cid), f"{case}: {p} is still held on {cid}")
        unmoved(case, sketch, now)
        print(f"ok   Trim at {click}: the top half between {left} and {right} goes, {cid} is the "
              f"bottom arc from {left} to {right}")

    # Break at the first click: two arcs meeting at the two points.
    case = "break"
    now = after(options.cli, work, case, design,
                {"cmd": "sketch.break", "sketch": uid, "curve": cid, "at": CLICKS[0]})
    made = curves(now)
    before = curves(sketch)
    check(cid in made, f"{case}: the circle {cid} went")
    arc(case, made[cid], circle["center"], left, right)
    new = [c for c in made if c not in before]
    check(len(new) == 1 and all(c in made for c in before),
          f"{case}: the curves are {sorted(made)}, not {sorted(before)} and one new arc")
    arc(case, made[new[0]], circle["center"], right, left)
    for piece in (cid, new[0]):
        for p in (left, right):
            check(not held_on(now, p, piece), f"{case}: {p} is still held on {piece}")
    unmoved(case, sketch, now)
    print(f"ok   Break at {CLICKS[0]}: {cid} keeps the bottom half, {new[0]} takes the top half, "
          f"both between {left} and {right}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
