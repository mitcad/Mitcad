# SPDX-License-Identifier: MIT
"""Blend Curve from a sketch arc's end to a Helix Curve's start, on the
reported design of MitCad Cloud report #1644 (mitcad#4332; never
committed).

The design is the reporter's in `cloud-1644/` under MITCAD_MITCAD_REPORTED,
found by its content id or by the id of the report's archive that holds it,
copied into the work folder. It holds two features and no body: Sketch1 on
XY with an arc about the origin (the centre line of a spring's pigtail) and
HelixCurve1 about Z (the main coils, its radius, pitch, turns and start
angle given). The report: Blend Curve would not join the arc to the helix,
and Move/Copy was not offered to lift the helix above the pigtail.

The checks, each by mitcad-cli run on the design with the real kernel:

- Blend Curve from the arc's end to HelixCurve1's start (`{"feature"}`),
  Curvature at both ends, evaluates; it starts on the arc's end and ends on
  the helix's start (both from the design's own values);
- Composite Curve joins the arc, the blend and the helix into one curve
  from the arc's free start to the helix's end, and a Pipe of 2 mm along it
  makes one valid solid;
- the same with the helix lifted 20 mm by Move/Copy first (the move's own
  curve), the blend reaching the lifted start.

Skipped when the folder or the design is not there.

  python3 blend-curve-helix-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, feature, find_design, load, run, value

FOLDER = "cloud-1644"
DESIGN = "53ce9170"  # design.mitcad
ARCHIVE = "e6501b1d"  # the report's archive that holds it
SKIP = "blend curve helix reported: skipped"

ON = 1e-6  # mm
LIFT = 20.0  # mm, the helix moved up


def the_arc(design):
    """Sketch1's uid, its one arc's id and the arc's start and end in the
    model (the sketch is on XY)."""
    sketch = feature(design, "Sketch1")
    check(sketch.get("plane") == "xy", f"Sketch1 is on {sketch.get('plane')}, not XY")
    entities = {e["id"]: e for e in sketch.get("entities", [])}
    arcs = [e for e in sketch.get("entities", []) if e.get("type") == "arc"]
    check(len(arcs) == 1, f"Sketch1 has {len(arcs)} arcs, not 1")

    def at(point):
        return list(entities[point]["at"]) + [0.0]

    return sketch["uid"], arcs[0]["id"], at(arcs[0]["start"]), at(arcs[0]["end"])


def the_helix(design):
    """HelixCurve1's uid, its start and its end in the model: about Z from
    the origin, its start angle round from X, its pitch up per turn."""
    helix = feature(design, "HelixCurve1")
    check(helix.get("axis") == "z", f"HelixCurve1 turns about {helix.get('axis')}, not Z")
    for key in ("left_handed", "flip", "growth"):
        check(key not in helix, f"HelixCurve1 has {key}")
    radius = value(design, helix["radius"])
    pitch = value(design, helix["pitch"])
    turns = value(design, helix["revolutions"])
    angle = value(design, helix.get("start_angle", 0.0))
    turn = angle + 2.0 * math.pi * turns
    start = [radius * math.cos(angle), radius * math.sin(angle), 0.0]
    end = [radius * math.cos(turn), radius * math.sin(turn), pitch * turns]
    return helix["uid"], start, end


def near(case, what, got, wanted):
    check(isinstance(got, list) and len(got) == 3 and math.dist(got, wanted) <= ON,
          f"{case}: {what} is {got}, not {wanted}")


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
    check(len(stored.get("features", [])) == 2, "the design has more than Sketch1 and HelixCurve1")
    sketch, arc, arc_start, arc_end = the_arc(stored)
    helix, helix_start, helix_end = the_helix(stored)

    for lifted in (False, True):
        case = "lifted" if lifted else "as-drawn"
        rise = LIFT if lifted else 0.0
        start = [helix_start[0], helix_start[1], helix_start[2] + rise]
        end = [helix_end[0], helix_end[1], helix_end[2] + rise]
        # The design's F1 and F2, then the script's features in order.
        steps = []
        coils = helix
        if lifted:
            steps += [
                {"cmd": "add_feature", "name": "Lift", "def": {
                    "type": "move", "bodies": [], "curves": [helix],
                    "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": LIFT}}},
                {"expect": {"feature": "Lift", "status": "ok"}},
            ]
            coils = "F3"
        first = 4 if lifted else 3
        blend, spring, wire = (f"F{first + i}" for i in range(3))
        steps += [
            {"cmd": "add_feature", "name": "Transition", "def": {
                "type": "blend_curve",
                "first": {"curve": {"sketch": sketch, "curve": arc}, "end": "end",
                          "continuity": "curvature"},
                "second": {"curve": {"feature": coils}, "end": "start",
                           "continuity": "curvature"}}},
            {"expect": {"feature": "Transition", "status": "ok"}},
            {"cmd": "add_feature", "name": "Spring", "def": {
                "type": "composite_curve",
                "curves": [{"sketch": sketch, "curve": arc}, {"feature": blend},
                           {"feature": coils}]}},
            {"expect": {"feature": "Spring", "status": "ok"}},
            {"cmd": "add_feature", "name": "Wire", "def": {
                "type": "pipe", "path": {"feature": spring}, "size": 2,
                "operation": "new_body"}},
            {"expect": {"feature": "Wire", "status": "ok"}},
            {"expect": {"bodies": 1}},
            {"expect": {"query": {"query": "check_geometry", "bodies": [f"{wire}.b0"],
                                  "intersections": False},
                        "result": {"bodies": [{"kind": "solid", "valid": True}]}}},
        ]
        # The blend's ends: the arc's end and the helix's (lifted) start.
        ends = run(options.cli, work, f"{case}-blend", design, steps,
                   query={"query": "sketch_curve_ends", "curve": {"feature": blend}})[1]
        near(case, "the blend's start", ends.get("start"), arc_end)
        near(case, "the blend's end", ends.get("end"), start)
        # The composite curve: from the arc's free start to the helix's end.
        ends = run(options.cli, work, f"{case}-spring", design, steps,
                   query={"query": "sketch_curve_ends", "curve": {"feature": spring}})[1]
        near(case, "the spring's start", ends.get("start"), arc_start)
        near(case, "the spring's end", ends.get("end"), end)
        print(f"ok   {case}: the arc's end {arc_end} joined to the helix's start {start}, "
              f"one path from {arc_start} to {end}, piped into one valid solid")
    return 0


if __name__ == "__main__":
    sys.exit(main())
