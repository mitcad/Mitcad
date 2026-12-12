# SPDX-License-Identifier: MIT
"""A Flange beside a contour flange whose bend relief is a Tear, on the
reported design of MitCad Cloud report #1700 (mitcad#4415; never
committed), built by the real kernel.

The design is the reporter's in `cloud-1700/` under MITCAD_MITCAD_REPORTED,
found by its content id (or its archive's), copied into the work folder.
Its SheetContourFlange1 stands on an edge of SheetFace1 with Offsets from
the Ends (35 mm and 50 mm), which leaves a free stretch of the edge on each
side of it; its own bend relief is a Tear (`slit`). SheetFlange5, made on
the first stretch while the relief was Round, names its stretch by a point
(`at`). The report: with the Tear, a new Flange on either stretch was
refused as soon as the edge was picked, and so was the edit of
SheetFlange5, with "the selected edge of the sheet runs in several
separate pieces".

The checks, by mitcad-cli run on the design with the timeline marker
before SheetFlange5 (as its edit and a pick there see the sheet), with the
contour flange's relief as saved (Tear) and as Round:

- the wall picked at a point of each stretch (`sheet_reference` with
  `at`) names that stretch: a straight boundary whose line holds the
  point and is no longer than the stretch; a Flange of 90 degrees, Length
  10 mm, Inside, on it builds, in preview and on OK, on the sheet's body;
- the edit of SheetFlange5 asks for its wall with its stored boundary and
  no point (`sheet_reference` with `boundary`): the answer is that
  boundary, on the first stretch; the edit's preview with the rules' bend
  relief builds, and with its own relief it is not refused for its edge.

On a failure the base panel's outline along the edge is printed (the
pieces of the panel's boundary near it), so that the log shows which
pieces answered.

Skipped when the folder or the design is not there.

  python3 sheet-flange-beside-tear-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import copy
import json
import math
import os
import sys

from reported_designs import fail, feature, find_design, load, run, value

FOLDER = "cloud-1700"
DESIGN = "283eb82d"  # the design
ARCHIVE = "b8aeaaee"  # the report's archive
SKIP = "sheet flange beside tear reported: skipped"
BODY = "F3.b0"
REFUSALS = ("several separate pieces", "no longer there")
NEAR = 1e-6  # mm
REACH = 10.0  # mm from each end of the edge, inside each free stretch


class Case:
    """The design, its marker and its diagnostics."""

    def __init__(self, cli, work, design, stored):
        self.cli = cli
        self.work = work
        self.design = design
        self.stored = stored
        self.diagnosed = False

    def run(self, case, steps, preview=None, query=None, save=None):
        return run(self.cli, self.work, case, self.design, steps, preview=preview, query=query,
                   save=save)

    def ask(self, case, steps, preview=None, query=None):
        """[`run`], the outline printed when mitcad-cli refuses it."""
        try:
            return self.run(case, steps, preview=preview, query=query)
        except SystemExit:
            self.check(False, f"{case}: mitcad-cli refused the run (above)", steps)
        return None, None

    def check(self, condition, message, steps):
        """Fails with `message`, the base panel's outline at the marker
        printed first."""
        if condition:
            return
        if not self.diagnosed:
            self.diagnosed = True
            try:
                _, state = self.run("diagnosis", steps, query={"query": "sheet_state", "body": BODY})
                outline(state, self.edge)
            except SystemExit:
                print("(no sheet state for the diagnosis)")
        fail(message)


def outline(state, edge):
    """Prints the base panel's boundary pieces that lie within 6 mm of the
    edge's line, with their curves."""
    (a, b) = edge
    length = math.dist(a, b)
    way = [(b[i] - a[i]) / length for i in range(2)]

    def off(p):
        d = [p[i] - a[i] for i in range(2)]
        return abs(d[0] * way[1] - d[1] * way[0])

    print(f"the sheet's status at the marker: {state.get('status')}, blockers "
          f"{state.get('blockers')}")
    for panel in state.get("panels", []):
        if panel.get("id", {}).get("feature") != "F3":
            continue
        for k, lp in enumerate(panel.get("region", {}).get("loops", [])):
            for segment in lp.get("segments", []):
                geometry = segment.get("geometry", {})
                ends = [geometry.get(key) for key in ("start", "end") if geometry.get(key)]
                if ends and all(off(p) > 6.0 for p in ends):
                    continue
                print(f"  panel {panel['id']} loop {k}: {json.dumps(segment.get('id'))} "
                      f"{json.dumps(geometry)}")


def flange(body, boundary):
    """A Flange of 90 degrees, Length 10 mm, Inside, on the whole stretch
    `boundary` names."""
    return {"type": "sheet_flange", "body": body, "boundary": boundary,
            "angle": math.pi / 2.0, "length": {"mode": "tangent", "value": 10},
            "position": "inside"}


def on_line(point, line):
    """How far `point` lies from the segment `line` across it, and whether
    its foot falls on the segment."""
    a, b = line["start"][:2], line["end"][:2]
    length = math.dist(a, b)
    d = [(b[i] - a[i]) / length for i in range(2)]
    w = [point[i] - a[i] for i in range(2)]
    along = w[0] * d[0] + w[1] * d[1]
    return abs(w[0] * d[1] - w[1] * d[0]), -NEAR <= along <= length + NEAR


def stretches(case, variant, steps, wall, edge, longest):
    """A pick at a point of each free stretch names that stretch, and a
    Flange on it builds."""
    (a, b) = edge
    length = math.dist(a, b)
    way = [(b[i] - a[i]) / length for i in range(2)]
    points = [[a[i] + REACH * way[i] for i in range(2)], [b[i] - REACH * way[i] for i in range(2)]]
    for n, point in enumerate(points):
        name = f"{variant}-pick-{n}"
        query = {"query": "sheet_reference", "body": BODY, "face": wall, "at": point + [0.0]}
        _, answer = case.ask(name, steps, query=query)
        boundary = answer.get("boundary")
        case.check(isinstance(boundary, dict), f"{name}: the pick names no boundary: {answer}", steps)
        case.check(answer.get("straight") is True, f"{name}: the pick is not straight: {answer}",
                   steps)
        case.check(boundary.get("at") is not None,
                   f"{name}: the pick names no point of its stretch: {answer}", steps)
        line = answer.get("line") or {}
        case.check("start" in line and "end" in line, f"{name}: the pick has no line: {answer}",
                   steps)
        across, held = on_line(point, line)
        case.check(across <= NEAR and held,
                   f"{name}: the picked stretch {line} does not hold the point {point}", steps)
        case.check(math.dist(line["start"][:2], line["end"][:2]) <= longest + NEAR,
                   f"{name}: the picked stretch {line} is longer than a free stretch", steps)
        definition = flange(BODY, boundary)
        preview, _ = case.ask(name + "-preview", steps,
                              preview={"cmd": "add_feature", "def": definition})
        case.check(preview.get("status") == "ok",
                   f"{name}: the Flange's preview is {preview.get('status')}: {preview.get('error')}",
                   steps)
        case.ask(name + "-add", steps + [
            {"cmd": "add_feature", "def": definition, "name": "StretchFlange"},
            {"expect": {"feature": "StretchFlange", "status": "ok", "body": BODY}}])
        print(f"ok   {variant}: the pick on stretch {n + 1} names it ({line['start']} to "
              f"{line['end']}), and a Flange on it builds")


def edit(case, variant, steps, wall, uid, definition, stretch):
    """The edit of SheetFlange5: its wall asked with its stored boundary,
    and its preview."""
    stored = definition["boundary"]
    name = f"{variant}-edit"
    query = {"query": "sheet_reference", "body": BODY, "face": wall, "boundary": stored}
    _, answer = case.ask(name + "-wall", steps, query=query)
    case.check(answer.get("boundary") == stored,
               f"{name}: the wall answers {answer.get('boundary')}, not the stored {stored}", steps)
    line = answer.get("line") or {}
    across, held = on_line(stored["at"], line)
    case.check(across <= NEAR and held and math.dist(line["start"][:2], line["end"][:2]) <= stretch
               + NEAR, f"{name}: the stored boundary is the stretch {line}", steps)
    preview, _ = case.ask(name + "-preview", steps,
                          preview={"cmd": "edit_feature", "uid": uid, "def": definition})
    error = preview.get("error") or ""
    case.check(not any(words in error for words in REFUSALS),
               f"{name}: the edit is refused for its edge: {error}", steps)
    plain = copy.deepcopy(definition)
    plain.pop("relief", None)
    preview, _ = case.ask(name + "-rules-relief", steps,
                          preview={"cmd": "edit_feature", "uid": uid, "def": plain})
    case.check(preview.get("status") == "ok",
               f"{name}: the edit with the rules' relief is {preview.get('status')}: "
               f"{preview.get('error')}", steps)
    print(f"ok   {variant}: the edit of SheetFlange5 keeps its stretch and builds "
          f"(with its own relief: {preview.get('status') if not error else error})")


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
    case = Case(options.cli, work, design, stored)
    contour = feature(stored, "SheetContourFlange1")
    face = feature(stored, "SheetFace1")
    target = feature(stored, "SheetFlange5")
    if contour.get("type") != "sheet_contour_flange" or (contour.get("relief") or {}).get(
            "type") != "slit":
        fail(f"SheetContourFlange1 is no contour flange with a Tear: {contour.get('relief')}")
    extent = contour.get("extent") or {}
    offsets = (value(stored, extent["start"]), value(stored, extent["end"]))
    if abs(offsets[0] - 35.0) > 1e-9 or abs(offsets[1] - 50.0) > 1e-9:
        fail(f"SheetContourFlange1's offsets are {offsets}, not 35 and 50")
    boundary = contour["boundary"]
    curve = boundary.get("curve", {})
    if boundary.get("panel", {}).get("feature") != face["uid"] or curve.get("type") != "sketch":
        fail(f"SheetContourFlange1 is not on a sketch edge of SheetFace1: {boundary}")
    if (target.get("boundary") or {}).get("curve") != curve or "at" not in target["boundary"]:
        fail(f"SheetFlange5 is not on the contour flange's edge by a point: {target.get('boundary')}")

    # The edge in SheetFace1's chart (its sketch's coordinates on the XY
    # plane, the body's coordinates too).
    sketch = next(f for f in stored["features"] if f.get("uid") == curve["sketch"])
    if sketch.get("plane") != "xy":
        fail(f"the edge's sketch is on {sketch.get('plane')}, not the XY plane")
    entities = {e["id"]: e for e in sketch.get("entities", [])}
    line = entities[curve["segment"].split("[", 1)[0]]
    edge = (entities[line["start"]]["at"], entities[line["end"]]["at"])
    case.edge = edge
    longest = max(offsets)
    wall = f"{face['uid']}:sheet_side0({curve['sketch']}:sheet_curve({curve['segment']}))"
    names = [f.get("name") for f in stored["features"]]
    marker = {"cmd": "set_marker", "position": names.index("SheetFlange5")}

    _, answer = case.run("definitions", [], query={"query": "feature", "uid": contour["uid"]})
    tear = answer.get("def")
    _, answer = case.run("flange5", [], query={"query": "feature", "uid": target["uid"]})
    flange5 = answer.get("def")
    if not isinstance(tear, dict) or not isinstance(flange5, dict):
        fail("the feature query gives no definitions")
    rounded = copy.deepcopy(tear)
    rounded["relief"] = {"type": "round", "width": 1, "depth": 2}
    for variant, steps in (
            ("tear", [marker]),
            ("round", [{"cmd": "edit_feature", "uid": contour["uid"], "def": rounded}, marker])):
        case.diagnosed = False
        stretches(case, variant, steps, wall, edge, longest)
        edit(case, variant, steps, wall, target["uid"], flange5, longest)
    return 0


if __name__ == "__main__":
    sys.exit(main())
