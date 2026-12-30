# SPDX-License-Identifier: MIT
"""A hole's rim projected into a sketch stays a circle when a Sheet Cut
rebuilds the sheet, and a sketch saved with a spline for it opens without a
warning (mitcad#7442), with the real kernel.

The plate (`plate.mitcad`): a sheet 120 x 60 x 2 (sheet_rules F1, sketch F2,
sheet_face F3) and a Hole of diameter 8 at (30, 30) (F4). A Sheet Cut of a
slot at x = 60 ... 64 across the whole plate divides it in two. The sheet is
then built from its regions, which stores the hole's rims as B-splines; the
piece with the hole keeps the body F3.b0 and its rims their names.

- in the design: a sketch with the top rim projected (linked), a circle of
  the user's concentric with it and a driving dimension of 2 between the two;
  then the slot and its Sheet Cut are put before the sketch. The projection
  is still a circle, the sketch has no warning and the user's circle is 2
  outside it; the hole made 10 across, both follow;
- linked: the plate inserted into an assembly, its rim projected into a
  sketch of the assembly with the same circle and dimension; Update Link then
  takes the plate with the Sheet Cut. The same holds;
- saved with the spline: a sketch on the divided plate as a version before
  mitcad#7442 stored it. A Composite Curve of the rim gives the rim as the
  body stores it, so its projection has that version's spline; in the saved
  file the projection's source is then written as the rim itself. A point is
  held on the spline. Opened, the sketch has no warning and the same spline
  with the point on it; the hole made 10 across, both follow. The rim
  projected into a new sketch there is a circle.

  python3 project-sheet-rim-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(60)
NEAR = 1e-6  # mm
CENTER = [30.0, 30.0]
GAP = 2.0  # mm, the dimension between the rim and the user's circle
RECTANGLE = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


class Cli:
    def __init__(self, cli, work):
        self.cli = cli
        self.work = work

    def run(self, name, steps, query, opened=None, save=None):
        """Runs the steps on the opened design; the query's answer after
        them."""
        script = os.path.join(self.work, f"{name}.json")
        with open(script, "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        asked = os.path.join(self.work, f"{name}-query.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(query, f)
        answer = os.path.join(self.work, f"{name}-answer.json")
        args = [self.cli, "run", script]
        if opened:
            args += ["--open", opened]
        if save:
            args += ["--save", save]
        args += ["--query", asked, answer]
        result = subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT,
                                check=False)
        check(result.returncode == 0,
              f"{name} ({result.returncode}):\n{result.stdout}{result.stderr}")
        with open(answer, encoding="utf-8") as f:
            return json.load(f)


def sketch_query(uid):
    return {"query": "sketch", "uid": uid}


def edges_query(body):
    return {"query": "edges", "body": body, "geometry": True}


def hole(diameter):
    return {"type": "hole", "placement": {"type": "plane", "plane": "xy",
                                          "points": [[*CENTER, 0]]},
            "flip": True, "diameter": diameter, "extent": {"type": "through_all"}}


def plate_steps():
    return [
        {"cmd": "add_feature", "def": {
            "type": "sheet_rules", "thickness": 2, "bend_radius": 3,
            "allowance": {"type": "k_factor", "k": 0.3}, "reference_side": "front",
            "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
            "corner_relief": {"type": "round", "width": 2, "depth": 3}}},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 120,
         "height": 60},
        {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1", "profiles": [
            {"sketch": "F2", "region": RECTANGLE}]}},
        {"cmd": "add_feature", "def": hole(8)},
        {"expect": {"feature": "F4", "status": "ok", "bodies": 1}},
    ]


def cut_steps(sketch, cut):
    """The slot across the plate and its Sheet Cut, as these features."""
    return [
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [60, -1], "width": 4,
         "height": 62},
        {"cmd": "add_feature", "def": {
            "type": "sheet_cut", "body": "F3.b0", "stationary": {"feature": "F3", "slot": 0},
            "profiles": [{"sketch": sketch, "region": RECTANGLE}]}},
        {"expect": {"feature": cut, "status": "ok", "bodies": 2}},
    ]


def rim(edges, radius, what):
    """The name of the hole's rim at z = 0."""
    names = [e["name"] for e in edges
             if e.get("name") and math.dist(e.get("center") or [9e9] * 3, [*CENTER, 0]) <= NEAR
             and abs((e.get("radius") or 0) - radius) <= NEAR]
    check(len(names) == 1, f"{what}: the hole's rim at z = 0 is {names} of {edges}")
    return names[0]


def entity(sketch, uid):
    return next((e for e in sketch["entities"] if e["id"] == uid), None)


def projected(sketch, what):
    """The curve of the sketch's one projection."""
    check(len(sketch["projections"]) == 1, f"{what}: its projections: {sketch['projections']}")
    curves = [entity(sketch, uid) for uid in sketch["projections"][0]["entities"]
              if uid.startswith("c")]
    check(len(curves) == 1 and curves[0] is not None, f"{what}: the rim's curves: {curves}")
    return curves[0]


def quiet(sketch, what):
    check(sketch["error"] is None and sketch["warnings"] == [],
          f"{what}: error {sketch['error']}, warnings {sketch['warnings']}")


def held_steps(sketch, uid):
    """On the sketch with the user's circle c1 and the projected rim: the two
    concentric, with a driving dimension between them."""
    rim_curve = projected(sketch, "the sketch as made")
    check(rim_curve["type"] == "circle" and rim_curve["id"] != "c1",
          f"the rim of the undivided plate comes in as {rim_curve}")
    return [
        {"cmd": "sketch.add_constraint", "sketch": uid,
         "constraint": {"type": "concentric", "a": rim_curve["id"], "b": "c1"}},
        {"cmd": "sketch.add_dimension", "sketch": uid, "value": GAP,
         "dimension": {"type": "concentric_distance", "a": rim_curve["id"], "b": "c1"}},
        {"expect": {"feature": uid, "status": "ok"}},
    ]


def check_held(sketch, before, radius, what):
    """The projection is the circle it was, of this radius, and what is on it
    stays."""
    quiet(sketch, what)
    curve = projected(sketch, what)
    check(curve["type"] == "circle" and curve["id"] == before["id"],
          f"{what}: the rim was the circle {before['id']} and is {curve}")
    at = curve["geometry"]
    check(math.dist(at["center"], CENTER) <= NEAR and abs(at["radius"] - radius) <= NEAR,
          f"{what}: the rim is at {at}, not {radius} about {CENTER}")
    users = entity(sketch, "c1")["geometry"]
    check(math.dist(users["center"], CENTER) <= NEAR
          and abs(users["radius"] - radius - GAP) <= NEAR,
          f"{what}: the user's circle is at {users}, not {GAP} outside the rim")
    dimensions = [d for d in sketch["dimensions"] if d["type"] == "concentric_distance"]
    check(len(dimensions) == 1 and not dimensions[0].get("driven")
          and abs(dimensions[0]["measured"] - GAP) <= NEAR,
          f"{what}: the dimension between the circles: {sketch['dimensions']}")
    print(f"ok   {what}: the rim is a circle of radius {radius:g}, the dimension holds")


def drawn(uid, source, **more):
    """In a new sketch: the user's circle c1 and the rim projected."""
    return [
        {"cmd": "sketch.circle", "sketch": uid, "mode": "center", "center": [31, 29],
         "radius": 6},
        {"cmd": "sketch.project", "sketch": uid, "source": source, "linked": True, **more},
    ]


def in_design(cli, plate, name):
    made = os.path.join(cli.work, "sketched.mitcad")
    sketch = cli.run("sketched", [{"cmd": "sketch.create"},
                                  *drawn("F5", name, body="F3.b0")],
                     sketch_query("F5"), opened=plate, save=made)
    before = projected(sketch, "the sketch as made")
    divided = os.path.join(cli.work, "sketched-divided.mitcad")
    sketch = cli.run("sketched-divided", [
        *held_steps(sketch, "F5"),
        {"cmd": "set_marker", "position": 4},
        *cut_steps("F6", "F7"),
        {"cmd": "set_marker", "position": 7},
        {"expect": {"feature": "F5", "status": "ok"}},
    ], sketch_query("F5"), opened=made, save=divided)
    check_held(sketch, before, 4.0, "in the design, the Sheet Cut before the sketch")
    sketch = cli.run("sketched-wider", [
        {"cmd": "edit_feature", "uid": "F4", "def": hole(10)},
        {"expect": {"feature": "F5", "status": "ok"}},
    ], sketch_query("F5"), opened=divided)
    check_held(sketch, before, 5.0, "in the design, the hole made wider")


def linked(cli, project):
    """The plate linked into an assembly: `v1/` whole, `v2/` divided."""
    v1, v2 = os.path.join(project, "v1"), os.path.join(project, "v2")
    plate = os.path.join(v1, "plate.mitcad")
    probe = os.path.join(v1, "assembly.mitcad")
    cli.run("assembly", [
        {"cmd": "insert_component", "path": plate, "base": v1, "name": "Plate"},
        {"cmd": "activate_component", "component": "Root"},
        {"cmd": "sketch.create"},
    ], {"query": "timeline"}, save=probe)
    with open(probe, encoding="utf-8") as f:
        design = json.load(f)
    base = next((c["link"]["feature"] for c in design.get("components", [])
                 if c.get("name") == "Plate" and isinstance(c.get("link"), dict)), None)
    sketches = [f["uid"] for f in design["features"] if f.get("type") == "sketch"]
    check(base is not None and len(sketches) == 1,
          f"the assembly: linked by {base}, its sketches {sketches}")
    uid, body = sketches[0], f"{base}.b0"
    name = rim(cli.run("assembly-edges", [], edges_query(body), opened=probe), 4.0,
               "the linked plate")
    made = os.path.join(v1, "assembly-sketched.mitcad")
    sketch = cli.run("assembly-sketched", drawn(uid, name, body=body, occurrence="O1"),
                     sketch_query(uid), opened=probe, save=made)
    before = projected(sketch, "the assembly's sketch as made")
    check(sketch["projections"][0].get("link"),
          f"the assembly's projection has no link: {sketch['projections']}")
    held = os.path.join(v1, "assembly-held.mitcad")
    sketch = cli.run("assembly-held", held_steps(sketch, uid), sketch_query(uid), opened=made,
                     save=held)
    check_held(sketch, before, 4.0, "linked, the whole plate")
    sketch = cli.run("assembly-updated", [
        {"cmd": "update_link", "component": "Plate", "base": v2},
        {"expect": {"feature": uid, "status": "ok"}},
    ], sketch_query(uid), opened=held)
    check_held(sketch, before, 4.0, "linked, the plate with the Sheet Cut")


def check_spline(sketch, before, radius, what):
    """The projection is the spline it was, on the circle of this radius,
    and the user's point p1 is on it."""
    quiet(sketch, what)
    curve = projected(sketch, what)
    check(curve["type"] == "spline" and curve["id"] == before["id"]
          and curve["control"] == before["control"],
          f"{what}: the rim was the spline {before} and is {curve}")
    ends = [curve["geometry"]["control"][k] for k in (0, -1)]
    check(all(abs(math.dist(p, CENTER) - radius) <= NEAR for p in ends),
          f"{what}: the spline starts and ends at {ends}, not {radius} from {CENTER}")
    held = [c for c in sketch["constraints"] if c["type"] == "coincident"]
    check(len(held) == 1 and held[0]["point"] == "p1" and held[0]["entity"] == curve["id"],
          f"{what}: the point's constraint: {sketch['constraints']}")
    at = entity(sketch, "p1")["at"]
    check(abs(math.dist(at, CENTER) - radius) <= NEAR,
          f"{what}: the point held on the spline is at {at}, not {radius} from {CENTER}")
    print(f"ok   {what}: no warning, the spline has radius {radius:g} and its point")


def saved_with_a_spline(cli, divided):
    name = rim(cli.run("divided-edges", [], edges_query("F3.b0"), opened=divided), 4.0,
               "the divided plate")
    # F7 the rim as the body stores it, F8 the sketch of an earlier version,
    # F9 a new one.
    made = os.path.join(cli.work, "splined.mitcad")
    sketch = cli.run("splined", [
        {"cmd": "add_feature", "def": {"type": "composite_curve",
                                       "curves": [{"body": "F3.b0", "edge": name}]}},
        {"expect": {"feature": "F7", "status": "ok"}},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_point", "sketch": "F8", "at": [30.5, 35]},
        {"cmd": "sketch.project", "sketch": "F8", "source": {"feature": "F7"}, "linked": True},
    ], sketch_query("F8"), opened=divided, save=made)
    before = projected(sketch, "the sketch of the stored rim")
    check(before["type"] == "spline",
          f"the divided plate no longer stores the rim as a spline, so this test shows nothing: "
          f"{before}")
    held = os.path.join(cli.work, "splined-held.mitcad")
    cli.run("splined-held", [
        {"cmd": "sketch.add_constraint", "sketch": "F8",
         "constraint": {"type": "coincident", "point": "p1", "entity": before["id"]}},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.project", "sketch": "F9", "source": name, "body": "F3.b0",
         "linked": True},
        {"expect": {"feature": "F8", "status": "ok"}},
    ], sketch_query("F8"), opened=made, save=held)
    with open(held, encoding="utf-8") as f:
        design = json.load(f)
    record = next(f for f in design["features"] if f["uid"] == "F8")["projections"][0]
    check(record["source"] == {"feature": "F7"} and record.get("by_geometry") is True,
          f"the saved projection: {record}")
    record["source"] = name
    record["body"] = "F3.b0"
    earlier = os.path.join(cli.work, "earlier.mitcad")
    with open(earlier, "w", encoding="utf-8") as f:
        json.dump(design, f, indent=1)

    opened = cli.run("earlier", [{"expect": {"feature": "F8", "status": "ok"}}],
                     sketch_query("F8"), opened=earlier)
    check_spline(opened, before, 4.0, "saved with the spline, opened")
    wider = cli.run("earlier-wider", [
        {"cmd": "edit_feature", "uid": "F4", "def": hole(10)},
        {"expect": {"feature": "F8", "status": "ok"}},
        {"expect": {"feature": "F9", "status": "ok"}},
    ], sketch_query("F8"), opened=earlier)
    check_spline(wider, before, 5.0, "saved with the spline, the hole made wider")
    new = cli.run("earlier-new", [], sketch_query("F9"), opened=earlier)
    quiet(new, "projected into a new sketch")
    curve = projected(new, "projected into a new sketch")
    check(curve["type"] == "circle" and abs(curve["geometry"]["radius"] - 4.0) <= NEAR,
          f"the divided plate's rim projected into a new sketch is {curve}")
    print("ok   projected into a new sketch: the divided plate's rim is a circle")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    cli = Cli(args.cli, work)
    project = os.path.join(work, "project")
    result = subprocess.run([args.cli, "project", "init", project, "--no-history"],
                            capture_output=True, text=True, timeout=TIMEOUT, check=False)
    check(result.returncode == 0, f"project init:\n{result.stdout}{result.stderr}")
    v1, v2 = os.path.join(project, "v1"), os.path.join(project, "v2")
    os.makedirs(v1)
    os.makedirs(v2)
    plate = os.path.join(v1, "plate.mitcad")
    divided = os.path.join(v2, "plate.mitcad")
    name = rim(cli.run("plate", plate_steps(), edges_query("F3.b0"), save=plate), 4.0,
               "the plate")
    cli.run("divided", cut_steps("F5", "F6"), {"query": "timeline"}, opened=plate, save=divided)

    in_design(cli, plate, name)
    linked(cli, project)
    saved_with_a_spline(cli, divided)
    return 0


if __name__ == "__main__":
    sys.exit(main())
