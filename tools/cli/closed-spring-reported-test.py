# SPDX-License-Identifier: MIT
"""The three springs of GitHub #2168 (mitcad#8169; never committed): the
designs in `github-2168/` under MITCAD_MITCAD_REPORTED, each found by its
features. A coil with a loop swept on at each end, five sweeps to be joined, and
one sweep along a composite curve, all of 46.5 turns at a pitch of 4.5 mm.

- The coil as reported (wire a little thinner than the pitch) and with wire as
  thick as the pitch: one valid body, larger by the wire, its loops joined.
- The five sweeps joined by one Combine: one valid body of as much material as
  they have together but for what they share; five again after undo, one after
  redo, and one in the saved design opened again.
- The sweep along the composite curve with the composite's own picks as its path
  instead: the same volume, also opened again.
- A front view of each on its empty A3 sheet, with its lines.

The reporter's two blend curves between the winding and the loops bend with a
radius of 1.05 mm, less than the wire's own 2.25 mm. A sweep along one of them
alone passes through itself there and says so in a warning; the one sweep along
the whole curve is refused for it. So the picks are compared with the composite
curve twice: at the reporter's wire both sweeps are refused in the same words, and
with wire thinner than the bend both are built.

check_geometry is not asked for faces that cross each other: the sweeps' 4.5 mm
circle stands square to the helix, whose turns lie 4.5 mm * cos(3.2 degrees) =
4.493 mm apart, so the reporter's turns reach 0.007 mm into each other as drawn.
That is the design's, not a fault of the operations tested here.

The time of each run is printed (reported_designs.timed_run), and the stages of a
sweep built in pieces and of a join.

  python3 closed-spring-reported-test.py --cli <mitcad-cli> --work <folder> --design coil|bodies|composite
"""

import argparse
import os
import re
import sys

from reported_designs import check, feature, find_design, load, run

FOLDER = "github-2168"
SKIP = "closed spring reported: skipped"
BODIES = {"query": "bodies", "properties": True}
TRACED = ("pipe folds:", "sweep-trace: ", "boolean-trace: ", "union-trace: ")  # printed as they come
# What is said of the blends, whose bend is tighter than the wire (a no-break space
# before each unit).
TOO_TIGHT = "the profile reaches 2.25\u00a0mm towards the center of a bend of the path with radius 1.05\u00a0mm"
THIN_WIRE = 1.6  # mm across: 0.8 mm from the path, less than the bend's radius


def named(name):
    return lambda design: any(f.get("name") == name for f in design.get("features", []))


def valid(uids):
    """These bodies and no others, each a valid solid."""
    return [{"expect": {"bodies": len(uids)}},
            {"expect": {"query": {"query": "check_geometry", "bodies": uids, "intersections": False},
                        "result": {"bodies": [{"kind": "solid", "valid": True}] * len(uids)}}}]


def told(cli, work, case, design, steps, save=None):
    """The volume of the bodies together at each BODIES query of `steps`."""
    answers = run(cli, work, case, design, steps, save=save, answers=True,
                  env={"MITCAD_TRACE_PIPE_FOLDS": "1", "MITCAD_SWEEP_TRACE": "1", "MITCAD_BOOLEAN_TRACE": "1",
                       "MITCAD_UNION_TRACE": "1"}, echo=TRACED)[2]
    volumes = []
    for step, answer in zip(steps, answers):
        if step.get("query") == BODIES:
            bodies = answer.get("bodies", answer) if isinstance(answer, dict) else answer
            volumes.append(sum(body.get("volume", (body.get("properties") or {}).get("volume")) for body in bodies))
    return volumes


def volume(cli, work, case, design, steps, save=None):
    """The volume of the bodies together after `steps`."""
    return told(cli, work, case, design, steps + [{"query": BODIES}], save=save)[0]


def sweeps_ok(design):
    return [{"expect": {"feature": f["name"], "status": "ok"}}
            for f in design["features"] if f["name"].startswith(("Coil", "Sweep"))]


def drawing(work, case):
    """A front view on the design's empty sheet, written as SVG."""
    return [{"cmd": "add_drawing_view", "drawing": "Drawing1", "sheet": 0, "type": "base", "direction": "front",
             "at": [210, 150], "scale": "1:2"},
            {"cmd": "export_drawing", "path": os.path.join(work, f"{case}.svg"), "drawing": "Drawing1", "title": case}]


def check_drawn(work, case):
    """The view of `drawing` has lines."""
    with open(os.path.join(work, f"{case}.svg"), encoding="utf-8") as f:
        text = f.read()
    start = text.find('id="view-front">')
    check(start >= 0, f"{case}: the sheet has no Front view")
    lines = len(re.findall(r"<(?:line|path|polyline) ", text[start:text.find("</g>", start)]))
    print(f"     {case}: {lines} lines drawn")
    check(lines >= 46, f"{case}: the view of 46.5 turns draws {lines} lines")


def coil_joined(cli, design):
    """The coil, thin and closed."""
    folder = os.path.dirname(design)
    stored = load(design)
    ok = sweeps_ok(stored) + valid([f"{feature(stored, 'Coil1')['uid']}.b0"])
    thin = volume(cli, folder, "thin", design, ok)
    closed = os.path.join(folder, "closed.mitcad")
    wire = {"cmd": "set_parameter", "name": "d14", "expression": "4.5 mm"}
    thick = volume(cli, folder, "closed", design, [wire] + ok, save=closed)
    check(thin < thick < thin * 1.002, f"the closed coil's volume {thick}, the thin one's {thin}")
    again = volume(cli, folder, "closed-reopened", closed, ok + drawing(folder, "coil-view"))
    check(abs(again - thick) < 1e-3, f"reopened {again}, saved {thick}")
    check_drawn(folder, "coil-view")
    print("ok   the coil at and just under its pitch, its loops joined")


def sweeps_joined(cli, design):
    """The five sweeps, joined."""
    folder = os.path.dirname(design)
    stored = load(design)
    uids = [f"{feature(stored, f'Sweep{i}')['uid']}.b0" for i in range(1, 6)]
    built = [{"expect": {"feature": f"Sweep{i}", "status": "ok"}} for i in (1, 3, 5)]
    built += [{"expect": {"feature": f"Sweep{i}", "status": "warning", "error_contains": TOO_TIGHT}} for i in (2, 4)]
    join = {"cmd": "add_feature", "def": {"type": "combine", "target": uids[0], "tools": uids[1:],
                                          "operation": "join"}}
    joined = os.path.join(folder, "joined.mitcad")
    whole = valid(uids[:1])
    steps = built + valid(uids) + [{"query": BODIES}, join] + whole + [{"cmd": "undo"}, {"expect": {"bodies": 5}},
                                                                       {"cmd": "redo"}] + whole + [{"query": BODIES}]
    apart, one = told(cli, folder, "joined", design, steps, save=joined)
    check(apart * 0.99 < one <= apart + 1e-3, f"joined {one}, apart {apart}")
    again = volume(cli, folder, "joined-reopened", joined, whole + drawing(folder, "bodies-view"))
    check(abs(again - one) < 1e-3, f"reopened {again}, saved {one}")
    check_drawn(folder, "bodies-view")
    print("ok   the five sweeps joined into one body")


def wire_of(design, sweep):
    """The sketch of the sweep's circle and the dimension of its size."""
    profile = sweep["profiles"][0]
    sketch = next(f for f in design["features"] if f["uid"] == profile["sketch"])
    circle = profile["region"][len("r{"):-1]
    sizes = [d for d in sketch.get("dimensions", [])
             if d.get("type") in ("diameter", "radius") and d.get("curve") == circle and not d.get("driven")]
    check(len(sizes) == 1, f"the wire's circle {circle} has {len(sizes)} sizes in {sketch}")
    return sketch["uid"], sizes[0]


def swept_along_picks(cli, design):
    """The sweep along the composite curve's own picks."""
    folder = os.path.dirname(design)
    stored = load(design)
    sweep = next(f for f in stored["features"] if f["name"].startswith("Sweep"))
    along_picks = {k: v for k, v in sweep.items() if k not in ("uid", "name", "component", "suppressed")}
    along_picks["path"] = {"joined": feature(stored, "CompositeCurve1")["curves"]}
    edit = {"cmd": "edit_feature", "uid": sweep["uid"], "def": along_picks}
    refused = {"expect": {"feature": sweep["name"], "status": "error", "error_contains": TOO_TIGHT}}
    built = [{"expect": {"feature": sweep["name"], "status": "ok"}}] + valid([f"{sweep['uid']}.b0"])
    sketch, size = wire_of(stored, sweep)
    thin = {"cmd": "sketch.set_dimension", "sketch": sketch, "dimension": size["id"],
            "value": f"{THIN_WIRE if size['type'] == 'diameter' else THIN_WIRE / 2} mm"}
    direct = os.path.join(folder, "direct.mitcad")
    steps = [refused, edit, refused, {"cmd": "undo"}, thin] + built + [
        {"query": BODIES}, edit] + built + [{"query": BODIES}]
    before, after = told(cli, folder, "direct", design, steps, save=direct)
    again = volume(cli, folder, "direct-reopened", direct, built + drawing(folder, "composite-view"))
    for held in (after, again):
        check(abs(held - before) < 1e-3, f"direct {held}, by the composite curve {before}")
    check_drawn(folder, "composite-view")
    print("ok   the sweep along the composite curve's own picks")


# By the design: the feature it is found by and what is done with it. Each has a
# ctest of its own, so that they run beside each other.
CASES = {
    "coil": ("Coil1", coil_joined),
    "bodies": ("Sweep5", sweeps_joined),
    "composite": ("CompositeCurve1", swept_along_picks),
}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--design", required=True, choices=sorted(CASES))
    options = parser.parse_args()
    feature_name, case = CASES[options.design]
    design = find_design(os.path.join(os.path.abspath(options.work), options.design), FOLDER, SKIP,
                         wanted=named(feature_name))
    if design is not None:
        case(options.cli, design)
    return 0


if __name__ == "__main__":
    sys.exit(main())
