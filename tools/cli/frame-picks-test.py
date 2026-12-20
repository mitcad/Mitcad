# SPDX-License-Identifier: MIT
# check-all sources: core/model/src/features/geom_ref.rs core/model/src/features/coordinate_system.rs
"""Straight curve features as lines, points as axis directions, a Y Axis
and a circular edge for Coordinate System (mitcad#5478, MitCad Cloud
report #2114), with the real kernel.

The reporter builds construction geometry from 3D points driven by
parameters: Point1 to Point3 of Points from Coordinates (d1 to d9),
CurveThroughPoints1 from Point1 to Point2 and CurveThroughPoints2 from
Point1 to Point3, both Straight. The case is rebuilt with commands, so that
the test runs without the private files; when `cloud-2114/` under
MITCAD_MITCAD_REPORTED holds the report's archive, the reporter's design in
it (both found by their content ids) is checked the same way. The features
are found by their names, the points' places read from the parameters.

On each design, every step a `mitcad-cli run`:

1. Plane Through Two Edges with the two curves (`{"feature": ...}`) is the
   plane through the three points; with d4 and d9 changed it is the plane
   through the moved points.
2. Coordinate System with Origin Point1, Z Axis CurveThroughPoints1 and X
   Axis CurveThroughPoints2: at Point1, Z from Point1 towards Point2, X
   towards Point3 turned square to Z. Z Axis Point2 and X Axis Point3
   (points as directions) give the same frame.
3. Origin Point1, X Axis Point2, Y Axis Point3 and no Z: right-handed, X
   towards Point2, Z = X x Y.
4. A Straight Curve Through Points of the three points and a spline one,
   each as Line 1 of Plane Through Two Edges, fail with the curve's name
   ("CurveThroughPoints3 ... is not one straight line").

On the rebuilt case also a circular edge: a disc of diameter 40 on XY,
10 mm high, its top rim as Origin and Z Axis, X Axis a point on the rim:
the frame at the rim's center (0, 0, 10), Z along +Z, X towards the point.

  python3 frame-picks-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os

from reported_designs import check, fail, find_design, load, run, timed_run

FOLDER = "cloud-2114"
ARCHIVE = "1ea30cb2"  # the report's archive
DESIGN = "f5329656"  # the design in it
LEFT_OUT = "frame picks: the reporter's design is left out"
TOL = 1e-6
POINTS = ("Point1", "Point2", "Point3")
CURVES = ("CurveThroughPoints1", "CurveThroughPoints2")
# The reported design's values of d1 to d9.
VALUES = [10, 10, 10, 100, 20, 15, 20, 50, 40]


def sub(a, b):
    return [a[i] - b[i] for i in range(3)]


def dot(a, b):
    return sum(a[i] * b[i] for i in range(3))


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def unit(a):
    n = math.sqrt(dot(a, a))
    return [c / n for c in a]


def near(what, found, expected):
    check(all(abs(found[i] - expected[i]) <= TOL for i in range(3)),
          f"{what}: {found}, expected {expected}")


def rebuilt_steps():
    """The reported case: d1 to d9, the points and the two curves; then
    the disc for the circular edge (Sketch1, Extrude1) and a point on its
    rim (Point4)."""
    steps = [{"cmd": "add_parameter", "name": f"d{i + 1}", "expression": f"{v} mm"}
             for i, v in enumerate(VALUES)]
    for k in range(3):
        steps.append({"cmd": "add_feature", "def": {
            "type": "construction_point",
            "definition": {"type": "coordinates", "frame": "origin",
                           "x": f"d{3 * k + 1}", "y": f"d{3 * k + 2}", "z": f"d{3 * k + 3}"}}})
    for to in ("F2", "F3"):
        steps.append({"cmd": "add_feature", "def": {
            "type": "curve_through_points", "form": "straight", "points": [{"at": "F1"}, {"at": to}]}})
    steps += [
        {"cmd": "sketch.create", "plane": "xy"},
        {"cmd": "sketch.add_circle", "sketch": "F6", "center": [0, 0], "diameter": 40},
        {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F6", "region": "r{c1}"}],
                                       "extent": {"type": "distance", "distance": 10},
                                       "operation": "new_body"}},
        {"cmd": "add_feature", "def": {"type": "construction_point",
                                       "definition": {"type": "coordinates", "frame": "origin",
                                                      "x": 20, "y": 0, "z": 10}}},
    ]
    return steps


def timeline(answer):
    features = answer.get("features", answer) if isinstance(answer, dict) else answer
    return {f["name"]: f for f in features}


def uid(features, name):
    check(name in features, f"no feature {name}: {sorted(features)}")
    return features[name]["uid"]


def datum_of(datums, features, name):
    feature = features.get(name)
    check(feature is not None, f"no feature {name}")
    check(feature.get("status") == "ok", f"{name}: {feature.get('status')} {feature.get('error')}")
    found = [d for d in datums if d.get("uid") == feature["uid"]]
    check(len(found) == 1, f"{name} has {len(found)} datums")
    return found[0]


def points_of(design):
    """Point1 to Point3 from the parameters d1 to d9 the design stores."""
    values = {p["name"]: float(p["value"]) for p in design.get("parameters", [])}
    return [[values[f"d{3 * k + i + 1}"] for i in range(3)] for k in range(3)]


def through(what, plane, points):
    origin, normal = plane["origin"], unit(plane["normal"])
    for p in points:
        off = dot(sub(p, origin), normal)
        check(abs(off) <= TOL, f"{what}: {p} lies {off} mm off the plane")
    print(f"ok   {what}: through the three points")


def frame_check(what, datum, origin, x, z):
    near(f"{what} origin", datum["origin"], origin)
    near(f"{what} Z", unit(datum["normal"]), z)
    near(f"{what} X", unit(datum["x_axis"]), x)
    near(f"{what} Y", unit(datum["y_axis"]), cross(z, x))
    print(f"ok   {what}")


def check_design(cli, work, case, design, disc):
    stored = load(design)
    names = timeline({"features": stored.get("features", [])})
    p1, p2, p3 = [uid(names, n) for n in POINTS]
    c1, c2 = [uid(names, n) for n in CURVES]
    # The two curves that are no line, first, for their uids.
    staged = os.path.join(work, f"{case}-staged.mitcad")
    bent = {"type": "curve_through_points", "form": "straight",
            "points": [{"at": p1}, {"at": p2}, {"at": p3}]}
    spline = {"type": "curve_through_points", "points": [{"at": p1}, {"at": p2}, {"at": p3}]}
    _, answer = run(cli, work, f"{case}-curves", design,
                    [{"cmd": "add_feature", "def": bent}, {"cmd": "add_feature", "def": spline}],
                    query={"query": "timeline"}, save=staged)
    features = timeline(answer)
    bent_uid, spline_uid = uid(features, "CurveThroughPoints3"), uid(features, "CurveThroughPoints4")

    def plane(line1, line2):
        return {"cmd": "add_feature", "def": {"type": "construction_plane", "definition": {
            "type": "two_edges", "line1": line1, "line2": line2}}}

    def frame(**fields):
        return {"cmd": "add_feature", "def": dict({"type": "coordinate_system"}, **fields)}

    steps = [
        plane({"feature": c1}, {"feature": c2}),  # Plane1
        frame(origin=p1, z_axis={"feature": c1}, x_axis={"feature": c2}),  # CoordinateSystem1
        frame(origin=p1, z_axis=p2, x_axis=p3),  # CoordinateSystem2
        frame(origin=p1, x_axis=p2, y_axis=p3),  # CoordinateSystem3
        plane({"feature": bent_uid}, {"feature": c1}),  # Plane2
        plane({"feature": spline_uid}, {"feature": c1}),  # Plane3
    ]
    if disc:
        rim = {"body": f"{uid(features, 'Extrude1')}.b0",
               "edge": f"E{{{uid(features, 'Extrude1')}:end(r{{c1}})|{uid(features, 'Extrude1')}:side(c1)}}"}
        steps.append(frame(origin=rim, z_axis=rim, x_axis=uid(features, "Point4")))  # CoordinateSystem4
    made = os.path.join(work, f"{case}-made.mitcad")
    _, (answer, datums) = run(cli, work, f"{case}-frames", staged, steps,
                              query=[{"query": "timeline"}, {"query": "datums"}], save=made)
    features = timeline(answer)
    one, two, three = points_of(load(made))

    through(f"{case}: Plane1 of the two curves", datum_of(datums, features, "Plane1"), [one, two, three])
    z = unit(sub(two, one))
    across = sub(three, one)
    x = unit(sub(across, [z[i] * dot(across, z) for i in range(3)]))
    frame_check(f"{case}: CoordinateSystem1, Z and X along the curves",
                datum_of(datums, features, "CoordinateSystem1"), one, x, z)
    frame_check(f"{case}: CoordinateSystem2, Z and X towards the points",
                datum_of(datums, features, "CoordinateSystem2"), one, x, z)
    xx = unit(sub(two, one))
    yy = unit(sub(across, [xx[i] * dot(across, xx) for i in range(3)]))
    frame_check(f"{case}: CoordinateSystem3, X and Y towards the points, Z = X x Y",
                datum_of(datums, features, "CoordinateSystem3"), one, xx, cross(xx, yy))
    for name, curve in (("Plane2", "CurveThroughPoints3"), ("Plane3", "CurveThroughPoints4")):
        feature = features.get(name, {})
        error = str(feature.get("error"))
        check(feature.get("status") == "error" and curve in error and "is not one straight line" in error,
              f"{case}: {name} of {curve}: {feature.get('status')} {error}")
        print(f"ok   {case}: {name}: {curve} is no line")
    if disc:
        frame_check(f"{case}: CoordinateSystem4 on the rim", datum_of(datums, features, "CoordinateSystem4"),
                    [0.0, 0.0, 10.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0])

    # d4 and d9 changed: the plane goes through the moved points.
    _, (answer, datums) = run(cli, work, f"{case}-moved", made,
                              [{"cmd": "set_parameter", "name": "d4", "value": 130},
                               {"cmd": "set_parameter", "name": "d9", "value": 70}],
                              query=[{"query": "timeline"}, {"query": "datums"}])
    moved = [list(one), list(two), list(three)]
    moved[1][0] = 130.0
    moved[2][2] = 70.0
    features = timeline(answer)
    through(f"{case}: Plane1 after d4 and d9", datum_of(datums, features, "Plane1"), moved)
    frame_check(f"{case}: CoordinateSystem2 after d4 and d9", datum_of(datums, features, "CoordinateSystem2"),
                moved[0], unit(sub(sub(moved[2], moved[0]),
                                   [c * dot(sub(moved[2], moved[0]), unit(sub(moved[1], moved[0])))
                                    for c in unit(sub(moved[1], moved[0]))])),
                unit(sub(moved[1], moved[0])))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)

    script = os.path.join(args.work, "rebuilt-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": "mitcad#5478: the reported case rebuilt, and a disc."}] + rebuilt_steps(), f,
                  indent=1)
    rebuilt = os.path.join(args.work, "rebuilt.mitcad")
    done = timed_run("rebuilt", [args.cli, "run", script, "--save", rebuilt])
    if done.returncode != 0:
        fail(f"the rebuilt case: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    check_design(args.cli, args.work, "rebuilt", rebuilt, True)

    reported = find_design(os.path.join(args.work, "reported"), FOLDER, LEFT_OUT, ids=(ARCHIVE, DESIGN))
    if reported is not None:
        check_design(args.cli, os.path.join(args.work, "reported"), "reported", reported, False)
    print("frame picks: ok")


if __name__ == "__main__":
    main()
