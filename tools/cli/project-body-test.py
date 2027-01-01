# SPDX-License-Identifier: MIT
"""Project of a whole body with the real kernel (mitcad#8213, GitHub
mitcad/Mitcad#2195): one pick gives its outline along the sketch's normal.

The body: a plate 5 high, 20 deep and WIDTH wide to where its round end
starts, with a block 9 high on its first 20 mm, bored through at (10, 10)
and with a pocket at (30, 10) that leaves 2 mm of the plate. The sketches lie
30 above XY, clear of it. Projected linked, the body gives three lines, an arc
and the bore's circle, which bound two profiles: no line of the step, none
of the pocket. As construction geometry the same curves bound none. The plate
made wider, the linked outlines follow and the unlinked one stays.

  python3 project-body-test.py --cli <mitcad-cli> --work <folder>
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
NEAR = 1e-5  # mm, and mm^2 for the areas
RECTANGLE = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
LINKED, UNLINKED, CONSTRUCTION = "F11", "F12", "F13"


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def plate(width):
    """The plate's profile: three sides and the round end."""
    def point(uid, x, y):
        return {"id": uid, "type": "point", "at": [x, y]}
    return {"type": "sketch", "plane": "xy", "entities": [
        point("p1", 0, 0), point("p2", width, 0), point("p3", width, 10),
        point("p4", width, 20), point("p5", 0, 20),
        {"id": "c6", "type": "line", "start": "p1", "end": "p2"},
        {"id": "c7", "type": "arc", "center": "p3", "start": "p2", "end": "p4"},
        {"id": "c8", "type": "line", "start": "p4", "end": "p5"},
        {"id": "c9", "type": "line", "start": "p5", "end": "p1"}]}


def extrude(sketch, region, distance, operation, **more):
    return {"cmd": "add_feature", "def": {
        "type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
        "extent": {"type": "distance", "distance": distance}, "operation": operation, **more}}


def offset_plane(distance):
    return {"cmd": "add_feature", "def": {
        "type": "construction_plane",
        "definition": {"type": "offset", "plane": "xy", "distance": distance}}}


def body_steps(region):
    onto = {"participants": ["F2.b0"]}
    return [
        extrude("F1", region, 5, "new_body"),
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 20,
         "height": 20},
        extrude("F3", RECTANGLE, 9, "join", **onto),
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_circle", "sketch": "F5", "center": [10, 10], "diameter": 6},
        extrude("F5", "r{c1}", 20, "cut", **onto),
        offset_plane(2),
        {"cmd": "sketch.create", "plane": "F7"},
        {"cmd": "sketch.add_circle", "sketch": "F8", "center": [30, 10], "diameter": 8},
        extrude("F8", "r{c1}", 10, "cut", **onto),
        {"expect": {"feature": "F9", "status": "ok", "bodies": 1}},
        offset_plane(30),
        {"cmd": "sketch.create", "plane": "F10"},
        {"cmd": "sketch.project", "sketch": LINKED, "body": "F2.b0", "linked": True},
        {"cmd": "sketch.create", "plane": "F10"},
        {"cmd": "sketch.project", "sketch": UNLINKED, "body": "F2.b0", "keep_source": True},
        {"cmd": "sketch.create", "plane": "F10"},
        {"cmd": "sketch.project", "sketch": CONSTRUCTION, "body": "F2.b0", "linked": True,
         "construction": True},
    ]


def run(cli, work, name, steps, uid, opened=None):
    """Runs the steps on the opened design and saves it; the sketch after
    them."""
    paths = {k: os.path.join(work, f"{name}{k}.json") for k in ("", "-query", "-answer")}
    with open(paths[""], "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    with open(paths["-query"], "w", encoding="utf-8") as f:
        json.dump({"query": "sketch", "uid": uid}, f)
    args = [cli, "run", paths[""], "--save", os.path.join(work, f"{name}.mitcad")]
    if opened:
        args += ["--open", os.path.join(work, f"{opened}.mitcad")]
    args += ["--query", paths["-query"], paths["-answer"]]
    result = subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT, check=False)
    check(result.returncode == 0, f"{name} ({result.returncode}):\n{result.stdout}{result.stderr}")
    with open(paths["-answer"], encoding="utf-8") as f:
        return json.load(f)


def check_outline(sketch, width, what, construction=False):
    check(sketch["error"] is None and sketch["warnings"] == [],
          f"{what}: error {sketch['error']}, warnings {sketch['warnings']}")
    curves = [e for e in sketch["entities"] if e["type"] != "point"]
    kinds = sorted(c["type"] for c in curves)
    check(kinds == ["arc", "circle", "line", "line", "line"], f"{what}: its curves are {curves}")
    check(all(bool(c.get("construction")) == construction for c in curves),
          f"{what}: construction geometry is not {construction}: {curves}")
    arc = next(c["geometry"] for c in curves if c["type"] == "arc")
    check(math.dist(arc["center"], [width, 10]) <= NEAR and abs(arc["radius"] - 10) <= NEAR,
          f"{what}: the round end is {arc}, not 10 about ({width}, 10)")
    bore = next(c["geometry"] for c in curves if c["type"] == "circle")
    check(math.dist(bore["center"], [10, 10]) <= NEAR and abs(bore["radius"] - 3) <= NEAR,
          f"{what}: the bore is {bore}")
    hole = math.pi * 9
    wanted = [] if construction else [hole, width * 20 + math.pi * 50 - hole]
    areas = sorted(r["area"] for r in sketch["regions"])
    check(len(areas) == len(wanted) and all(abs(a - b) <= NEAR for a, b in zip(areas, wanted)),
          f"{what}: its profiles have the areas {areas}, not {wanted}")
    print(f"ok   {what}: the outline is {width} wide with its arc and the bore")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)

    profile = run(args.cli, work, "profile", [{"cmd": "add_feature", "def": plate(40)}], "F1")
    check(len(profile["regions"]) == 1, f"the plate's profiles: {profile['regions']}")
    linked = run(args.cli, work, "body", body_steps(profile["regions"][0]["key"]), LINKED,
                 opened="profile")
    check([p["source"] for p in linked["projections"]] == [{"whole_body": True}],
          f"the linked sketch's projections: {linked['projections']}")
    check_outline(linked, 40, "linked")
    check_outline(run(args.cli, work, "construction", [], CONSTRUCTION, opened="body"), 40,
                  "as construction geometry", construction=True)

    wider = [{"cmd": "edit_feature", "uid": "F1", "def": plate(50)}]
    check_outline(run(args.cli, work, "wider", wider, LINKED, opened="body"), 50,
                  "linked, the plate made wider")
    check_outline(run(args.cli, work, "wider-construction", [], CONSTRUCTION, opened="wider"), 50,
                  "as construction geometry, the plate made wider", construction=True)
    check_outline(run(args.cli, work, "wider-unlinked", [], UNLINKED, opened="wider"), 40,
                  "unlinked, the plate made wider")
    return 0


if __name__ == "__main__":
    sys.exit(main())
