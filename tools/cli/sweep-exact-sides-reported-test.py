# SPDX-License-Identifier: MIT
"""Sweep along a path in no plane on the reporter's design of MitCad Cloud
report #2302 (mitcad#5958; never committed): the sides along the path's
lines are cylinders.

The design is in `cloud-2302/` under MITCAD_MITCAD_REPORTED, found by its
content id or by the report's archive's, copied into the work folder. A
circle of radius 5 (Sketch3, on a plane square to Sketch1's line at its
start) is swept (Sweep1, New Body, body F8.b0) along CompositeCurve1:
Sketch1's line on XY, BlendCurve1 (Tangent at both ends) and Sketch2's line
on a plane 43 mm above XY, a smooth path in no plane. Before mitcad#5958 every
side was a B-spline surface, also along the two lines; now each line's side
is a cylinder of radius 5 along it and only BlendCurve1's is a B-spline.

The checks, by one mitcad-cli run of the design as saved:

- Sweep1 builds `ok` and its body is one valid solid;
- Body1 has five faces: two planar caps, a cylinder of radius 5 (within
  1e-6 mm) along X (Sketch1's line) and one along Y (Sketch2's line), and
  one B-spline face (BlendCurve1's);
- its volume is the circle's area times the path's length within 0.1 %,
  the path's length taken from the sides' area (a tube of radius r about a
  path of length L has sides of area 2 pi r L and holds pi r^2 L).

Skipped when the folder or the design is not there.

  python3 sweep-exact-sides-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-2302"
DESIGN = "c54f5c0a"  # the design attached to the report
ARCHIVE = "1d8925c1"  # the report's archive
SKIP = "sweep exact sides reported: skipped"

SWEEP = "F8"
COMPOSITE = "F7"
BODY = "F8.b0"
RADIUS = 5.0
CLOSE = 1e-6  # mm: a cylinder's radius, as the faces query reads it
PARALLEL = 1e-6  # the cylinders' axes along X and Y
VOLUME = 1e-3  # relative


def axis_along(face, direction):
    axis = face.get("axis") or []
    if len(axis) != 3:
        return False
    norm = math.sqrt(sum(a * a for a in axis))
    return norm > 0.0 and abs(abs(sum(a * d for a, d in zip(axis, direction))) / norm - 1.0) < PARALLEL


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = load(design)
    by_uid = {f.get("uid"): f for f in stored.get("features", [])}
    sweep, composite = by_uid.get(SWEEP, {}), by_uid.get(COMPOSITE, {})
    check(sweep.get("type") == "sweep" and sweep.get("path") == {"feature": COMPOSITE},
          f"{SWEEP} is not a sweep along {COMPOSITE}: {sweep}")
    check(composite.get("type") == "composite_curve" and len(composite.get("curves") or []) == 3,
          f"{COMPOSITE} is not a Composite Curve of three curves: {composite}")

    steps = [{"expect": {"feature": SWEEP, "status": "ok"}},
             {"expect": {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                         "result": {"bodies": [{"kind": "solid", "valid": True}]}}}]
    queries = [{"query": "bodies", "properties": True},
               {"query": "faces", "body": BODY, "geometry": True}]
    _, (bodies, faces) = run(options.cli, work, "sweep", design, steps, query=queries)

    bodies = bodies.get("bodies", bodies) if isinstance(bodies, dict) else bodies
    found = [b for b in bodies if b.get("uid") == BODY]
    check(len(found) == 1, f"no single {BODY} in the bodies: {bodies}")
    body = found[0]
    for key in ("volume", "area"):
        check(isinstance(body.get(key), (int, float)), f"{BODY} has no {key}: {body}")

    faces = faces.get("faces", faces) if isinstance(faces, dict) else faces
    kinds = sorted(f.get("surface") for f in faces)
    print(f"Body1's faces: {', '.join(kinds)}")
    check(len(faces) == 5, f"{BODY} has {len(faces)} faces, not 5: {kinds}")
    planes = [f for f in faces if f.get("surface") == "plane"]
    cylinders = [f for f in faces if f.get("surface") == "cylinder"]
    splines = [f for f in faces if f.get("surface") == "bspline"]
    check(len(planes) == 2, f"{BODY} has {len(planes)} planar faces, not the two caps: {kinds}")
    check(len(cylinders) == 2, f"{BODY} has {len(cylinders)} cylinders, not one along each line: {kinds}")
    check(len(splines) == 1, f"{BODY} has {len(splines)} B-spline faces, not BlendCurve1's alone: {kinds}")
    for face in cylinders:
        check(abs(face.get("radius", 0.0) - RADIUS) < CLOSE, f"a cylinder's radius is not {RADIUS}: {face}")
    check(any(axis_along(f, (1.0, 0.0, 0.0)) for f in cylinders), f"no cylinder along Sketch1's line: {cylinders}")
    check(any(axis_along(f, (0.0, 1.0, 0.0)) for f in cylinders), f"no cylinder along Sketch2's line: {cylinders}")

    # The path's length from the sides' area: the body's area less the caps'.
    caps = 2.0 * math.pi * RADIUS * RADIUS
    length = (body["area"] - caps) / (2.0 * math.pi * RADIUS)
    expected = math.pi * RADIUS * RADIUS * length
    check(abs(body["volume"] - expected) <= VOLUME * expected,
          f"{BODY} holds {body['volume']:.4f} mm3, not the circle's area times the path's length "
          f"({length:.4f} mm): {expected:.4f} mm3")
    print(f"ok   Sweep1: one valid solid, {body['volume']:.4f} mm3 of {expected:.4f} mm3 (the path {length:.4f} mm), "
          f"the sides along the lines cylinders of radius {RADIUS:g}, BlendCurve1's a B-spline")
    return 0


if __name__ == "__main__":
    sys.exit(main())
