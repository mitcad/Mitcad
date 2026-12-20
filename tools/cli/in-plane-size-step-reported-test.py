# SPDX-License-Identifier: MIT
"""Size per Step across the pattern only (`size_step_mode` `in_plane`,
mitcad#5710) on the reported plate, with the real kernel. Everything is
made by `mitcad-cli run` in the work folder, as the report gave it: a
100 x 60 x 3 mm plate (F1.b0, z from 0 to 3), a 4 mm circle at (5, 5) on
XY (F2) cut 3 mm up through it (F3), and a Rectangular Pattern of the cut
(F4): 10 along X 10 mm apart at Size per Step 90, 6 along Y 10 mm apart,
the grid clear of the plate's edges.

The checks, each on the body's edges and faces, not on its cylinders:

- With the option, for the fixed distance of 3 mm (Compute Option Adjust
  and Identical), a two-sided 6 + 6 mm cut, Through All and To Object (a
  plane at z = 3): every one of the 60 copies opens both faces of the
  plate, a circle of radius 2 · 0.9^i at its place on z = 0 and on z = 3
  (i its step along X); the top and bottom faces each lose those circles'
  area; the plate keeps 18000 - 3 · sum of their areas, about
  16954.24 mm3; no warning.
- Without the option, as before (mitcad#5626): the copies scale in depth
  too, so only the first column opens the top face, every copy the bottom
  one (the other copies end in a disc facing down), and the plate keeps
  18000 - sum of 3 · 0.9^i times their areas.

  python3 in-plane-size-step-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(600)

BODY = "F1.b0"
PATTERN = "F4"
LENGTH, WIDTH, THICKNESS = 100.0, 60.0, 3.0
RADIUS = 2.0
ORIGIN = (5.0, 5.0)  # the circle's centre: the grid clear of the edges
COLUMNS, ROWS, SPACING = 10, 6, 10.0
STEP = 0.9  # Size per Step 90 % along X
NEAR = 1e-6  # mm: centres and radii agree within this
VOLUME = 1e-3  # mm3, besides a share of the plate's
SHARE = 1e-7


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def write(path, value):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(value, f, indent=1)


def read(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def add(uid, definition):
    return {"cmd": "add_feature", "uid": uid, "def": definition}


def design(extent, in_plane=True, compute="adjust"):
    """The plate, the circle, its cut with `extent` and the pattern."""
    pattern = {"type": "rectangular_pattern",
               "objects": {"type": "features", "features": ["F3"]},
               "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": COLUMNS,
                              "distance": SPACING, "size_step": "90"},
               "direction2": {"axis": {"type": "origin", "axis": "y"}, "quantity": ROWS,
                              "distance": SPACING},
               "distance_type": "spacing", "compute": compute}
    if in_plane:
        pattern["size_step_mode"] = "in_plane"
    return [
        {"comment": "mitcad#5710: the reported plate and its graded cut."},
        add("F1", {"type": "box",
                   "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
                   "corner": [0, 0], "length": LENGTH, "width": WIDTH, "height": THICKNESS,
                   "operation": "new_body"}),
        add("F2", {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": list(ORIGIN), "fixed": True},
            {"id": "c2", "type": "circle", "center": "p1", "radius": RADIUS}]}),
        add("F3", {"type": "extrude", "profiles": [{"sketch": "F2", "region": "r{c2}"}],
                   "extent": extent, "operation": "cut"}),
        {"expect": {"feature": "F3", "status": "ok"}},
        add(PATTERN, pattern),
        {"expect": {"feature": PATTERN, "status": "ok"}},
    ]


QUERIES = [
    {"query": "bodies", "volumes": True},
    {"query": "edges", "body": BODY, "geometry": True, "curve": "circle"},
    {"query": "faces", "body": BODY, "normal": [0, 0, 1], "geometry": True},
    {"query": "faces", "body": BODY, "normal": [0, 0, -1], "geometry": True},
    {"query": "feature", "uid": PATTERN},
]


def run(cli, work, case, steps):
    """The answers of QUERIES after the script `steps` on a new design."""
    script = os.path.join(work, f"{case}.json")
    write(script, steps)
    arguments = [cli, "run", script]
    answers = []
    for i, query in enumerate(QUERIES):
        asked = os.path.join(work, f"{case}-query{i}.json")
        write(asked, query)
        answers.append(os.path.join(work, f"{case}-answer{i}.json"))
        arguments += ["--query", asked, answers[-1]]
    done = subprocess.run(arguments, cwd=work, capture_output=True, text=True,
                          timeout=TIMEOUT, check=False)
    check(done.returncode == 0, f"{case}: mitcad-cli run failed ({done.returncode}):\n"
                                f"{done.stdout}{done.stderr}")
    return [read(path) for path in answers]


def openings():
    """Each copy's centre (x, y) and radius, by its steps (i, j)."""
    return {(i, j): (ORIGIN[0] + SPACING * i, ORIGIN[1] + SPACING * j, RADIUS * STEP ** i)
            for i in range(COLUMNS) for j in range(ROWS)}


def circles_at(edges, z):
    """The circles of the edges answer on the plane at height z: centre
    (x, y) and radius."""
    found = []
    for edge in edges:
        centre = edge.get("center")
        if centre is not None and abs(centre[2] - z) < NEAR:
            found.append((centre[0], centre[1], edge["radius"]))
    return found


def opens(circles, x, y, r):
    return any(abs(cx - x) < NEAR and abs(cy - y) < NEAR and abs(cr - r) < NEAR
               for cx, cy, cr in circles)


def face_areas(answer, case, side):
    """The areas of the faces facing the `side`, largest first."""
    check(isinstance(answer, dict) and isinstance(answer.get("faces"), list),
          f"{case}: the {side} faces query answered {str(answer)[:400]}")
    return sorted((face["area"] for face in answer["faces"]), reverse=True)


def face_area(found, case, side):
    """The area of the plate's one face facing the `side`."""
    areas = found[f"{side}_areas"]
    check(len(areas) == 1, f"{case}: {len(areas)} faces on the {side}, not 1")
    return areas[0]


def state(cli, work, case, steps):
    bodies, edges, top, bottom, feature = run(cli, work, case, steps)
    check(isinstance(bodies, list) and len(bodies) == 1 and bodies[0].get("uid") == BODY,
          f"{case}: the bodies are {str(bodies)[:400]}")
    check(isinstance(edges, dict) and isinstance(edges.get("edges"), list),
          f"{case}: the edges query answered {str(edges)[:400]}")
    check(isinstance(feature, dict) and feature.get("status") in ("ok", "warning"),
          f"{case}: the pattern answered {str(feature)[:400]}")
    return {"volume": bodies[0]["volume"],
            "top": circles_at(edges["edges"], THICKNESS),
            "bottom": circles_at(edges["edges"], 0.0),
            "top_areas": face_areas(top, case, "top"),
            "bottom_areas": face_areas(bottom, case, "bottom"),
            "warnings": feature.get("warnings") or []}


def across(cli, work, case, extent, compute="adjust"):
    """With the option: all 60 copies through, at their sizes."""
    found = state(cli, work, case, design(extent, True, compute))
    check(not found["warnings"], f"{case}: warnings {found['warnings']}")
    holes = openings()
    for (i, j), (x, y, r) in holes.items():
        for side in ("bottom", "top"):
            check(opens(found[side], x, y, r),
                  f"{case}: copy ({i}, {j}) does not open the {side} face with radius {r} at "
                  f"({x}, {y}): {sorted(found[side])[:12]}")
    holes_area = sum(math.pi * r * r for _, _, r in holes.values())
    for side in ("bottom", "top"):
        area = face_area(found, case, side)
        check(abs(area - (LENGTH * WIDTH - holes_area)) < 1e-4,
              f"{case}: the {side} face has {area:.6f} mm2, not {LENGTH * WIDTH - holes_area:.6f}")
    whole = LENGTH * WIDTH * THICKNESS
    expected = whole - THICKNESS * holes_area
    check(abs(found["volume"] - expected) <= VOLUME + SHARE * whole,
          f"{case}: the plate keeps {found['volume']:.6f} mm3, not {expected:.6f}")
    print(f"ok   {case}: {len(holes)} copies open both faces, the plate keeps "
          f"{found['volume']:.2f} mm3")


def uniform(cli, work):
    """Without the option, as before: the copies shallower, only the first
    column through."""
    case = "uniform"
    found = state(cli, work, case, design({"type": "distance", "distance": THICKNESS}, False))
    holes = openings()
    for (i, j), (x, y, r) in holes.items():
        check(opens(found["bottom"], x, y, r),
              f"{case}: copy ({i}, {j}) does not open the bottom face")
        check(opens(found["top"], x, y, r) == (i == 0),
              f"{case}: copy ({i}, {j}) {'does not open' if i == 0 else 'opens'} the top face")
    # The top face loses the first column's circles; facing down are the
    # bottom face, which loses every copy's circle, and the end of each
    # blind copy (i > 0), a disc of its radius.
    holes_area = sum(math.pi * r * r for _, _, r in holes.values())
    through_area = sum(math.pi * r * r for (i, _), (_, _, r) in holes.items() if i == 0)
    top = face_area(found, case, "top")
    check(abs(top - (LENGTH * WIDTH - through_area)) < 1e-4,
          f"{case}: the top face has {top:.6f} mm2, not {LENGTH * WIDTH - through_area:.6f}")
    expected_down = sorted([LENGTH * WIDTH - holes_area]
                           + [math.pi * r * r for (i, _), (_, _, r) in holes.items() if i > 0],
                           reverse=True)
    down = found["bottom_areas"]
    check(len(down) == len(expected_down)
          and all(abs(a - b) < 1e-4 for a, b in zip(down, expected_down)),
          f"{case}: the faces facing down have {len(down)} areas {[round(a, 4) for a in down[:8]]}, "
          f"not {len(expected_down)} {[round(a, 4) for a in expected_down[:8]]}")
    whole = LENGTH * WIDTH * THICKNESS
    expected = whole - sum(math.pi * r * r * THICKNESS * STEP ** i for (i, _), (_, _, r) in holes.items())
    check(abs(found["volume"] - expected) <= VOLUME + SHARE * whole,
          f"{case}: the plate keeps {found['volume']:.6f} mm3, not {expected:.6f}")
    print(f"ok   {case}: as before, {ROWS} copies through, the plate keeps {found['volume']:.2f} mm3")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    cli = options.cli
    distance = {"type": "distance", "distance": THICKNESS}
    across(cli, work, "distance", distance)
    across(cli, work, "distance-identical", distance, "identical")
    across(cli, work, "two-sided", {"type": "two_sides",
                                    "side1": {"type": "distance", "distance": 6},
                                    "side2": {"type": "distance", "distance": 6}})
    across(cli, work, "through-all", {"type": "through_all"})
    across(cli, work, "to-object", {"type": "to_object", "object": {
        "type": "plane", "plane": {"origin": [0, 0, THICKNESS], "normal": [0, 0, 1]}}})
    uniform(cli, work)
    return 0


if __name__ == "__main__":
    sys.exit(main())
