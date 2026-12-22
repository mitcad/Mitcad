# SPDX-License-Identifier: MIT
"""The dimensioned corner of the reported design of GitHub mitcad/Mitcad#1814
(mitcad#5778, after mitcad#5551; never committed) separated and opened.

The design (saved with MitCad 0.93.0) is the reporter's in `github-1814/`
under MITCAD_MITCAD_REPORTED, found by its content id or by the id of the
report's archive that holds it, copied into the work folder. In its
Sketch2 the horizontal line c14 runs from the corner p11 to p15 and the
vertical line c18 from p17 down to p11: the two lines share their end with
no Coincident to delete. Horizontal k9 holds c14, Vertical k13 and a
20 mm length dimension (k14) hold c18, which hangs from a horizontal arm
that moves up and down only. The report: the corner could not be opened,
and a press near either line's end moved both lines as joined.

The checks, each by mitcad-cli run on the design (the commands sketch mode
sends), on the sketch query's answer and the design saved after them:

- as stored, the sketch query lists the corner as a joint of c14 and c18;
- Delete of the joint's Coincident symbol (sketch.separate_point) and
  Split at Point clicked at the corner on either line (sketch.break, mode
  point): c14 keeps p11, c18 ends at a new point at the same place, the
  corner is no longer a joint; the other joints, every constraint (k9,
  k13 among them) and every dimension (k14 among them) are as the design
  saved without the command has them;
- separated, p11 dragged to a free place moves alone (c14 stays
  horizontal) and c18's new end dragged 5 mm down moves alone with the arm
  (c18 keeps its x and its 20 mm), p11 staying; the design saved after the
  drags and opened again keeps the two ends apart where they were;
- undo after the separation and a drag undoes the drag (the corner stays
  separated), the next undo joins the corner again: one step each.

Skipped when the folder or the design is not there.

  python3 sketch-separate-corner-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, feature, find_design, load, run, value

FOLDER = "github-1814"
DESIGN = "5d756248"  # the design in the report's archive
ARCHIVE = "46f7cdb9"  # the report's archive
SKIP = "sketch separate corner reported: skipped"

SKETCH = "Sketch2"
CORNER, FAR, TOP = "p11", "p15", "p17"
HORIZONTAL, VERTICAL = "c14", "c18"
SAME = 1e-9  # mm: the new end at the corner
REACHED = 1e-6  # mm: a drag's goal reached
KEPT = 1e-9  # mm: a point where it was saved, after opening again


def entities(sketch):
    return {e["id"]: e for e in sketch.get("entities", [])}


def at(sketch, point):
    return entities(sketch)[point]["at"]


def by_id(items, wanted):
    found = [i for i in items if i.get("id") == wanted]
    check(len(found) == 1, f"{len(found)} constraints or dimensions {wanted}, not 1")
    return found[0]


def stored_corner(design, sketch):
    """The corner as the report describes it, in the design as stored."""
    e = entities(sketch)
    check(e[HORIZONTAL].get("start") == CORNER and e[HORIZONTAL].get("end") == FAR,
          f"{HORIZONTAL} is {e[HORIZONTAL]}, not a line from {CORNER} to {FAR}")
    check(e[VERTICAL].get("start") == TOP and e[VERTICAL].get("end") == CORNER,
          f"{VERTICAL} is {e[VERTICAL]}, not a line from {TOP} to {CORNER}")
    constraints = sketch.get("constraints", [])
    check(by_id(constraints, "k9") == {"id": "k9", "type": "horizontal", "line": HORIZONTAL},
          f"k9 is {by_id(constraints, 'k9')}")
    check(by_id(constraints, "k13") == {"id": "k13", "type": "vertical", "line": VERTICAL},
          f"k13 is {by_id(constraints, 'k13')}")
    length = by_id(sketch.get("dimensions", []), "k14")
    check(length.get("type") == "length" and length.get("line") == VERTICAL
          and abs(value(design, length["value"]) - 20.0) <= 1e-9,
          f"k14 is {length}, not the 20 mm length of {VERTICAL}")
    coincident = [c for c in constraints if c.get("type") == "coincident"
                  and CORNER in (c.get("point"), c.get("entity"))]
    check(not coincident, f"a Coincident holds {CORNER}: {coincident}")


def joints_without_corner(joints):
    return [j for j in joints if j.get("point") != CORNER]


def separated(case, baseline, sketch, joints, others):
    """The corner separated: c14 keeps p11, c18 ends at a new point at the
    same place; the rest as in `baseline`. Returns the new point."""
    e = entities(sketch)
    check(e[HORIZONTAL].get("start") == CORNER, f"{case}: {HORIZONTAL} is {e[HORIZONTAL]}")
    end = e[VERTICAL].get("end")
    check(e[VERTICAL].get("start") == TOP and end not in (None, CORNER)
          and end not in entities(baseline),
          f"{case}: {VERTICAL} is {e[VERTICAL]}, not a line from {TOP} to a new end")
    check(math.dist(at(sketch, end), at(sketch, CORNER)) <= SAME,
          f"{case}: the new end {end} is at {at(sketch, end)}, the corner at {at(sketch, CORNER)}")
    check(sorted(e) == sorted(list(entities(baseline)) + [end]),
          f"{case}: the entities are {sorted(e)}, not those saved and {end}")
    check(joints == others, f"{case}: the joints are {joints}, not {others}")
    for key in ("constraints", "dimensions"):
        check(sketch.get(key) == baseline.get(key),
              f"{case}: the {key} changed:\n{sketch.get(key)}\nnot\n{baseline.get(key)}")
    return end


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
    stored_corner(stored, feature(stored, SKETCH))
    uid = feature(stored, SKETCH)["uid"]
    query = {"query": "sketch", "uid": uid}

    # As stored (and saved by this version, the baseline): the corner is a
    # joint the sketch query lists.
    saved = os.path.join(work, "stored.mitcad")
    _, answer = run(options.cli, work, "stored", design, [], query=query, save=saved)
    baseline = feature(load(saved), SKETCH)
    joints = answer.get("joints", [])
    check({"point": CORNER, "curves": [HORIZONTAL, VERTICAL]} in joints,
          f"the corner is not a joint of {HORIZONTAL} and {VERTICAL}: {joints}")
    others = joints_without_corner(joints)
    corner = at(baseline, CORNER)
    print(f"ok   as stored: {CORNER} at {corner} is the joint of {HORIZONTAL} and {VERTICAL}")

    # Each route separates the corner the same way.
    routes = {
        "delete": {"cmd": "sketch.separate_point", "sketch": uid, "point": CORNER},
        f"split-{HORIZONTAL}": {"cmd": "sketch.break", "sketch": uid, "curve": HORIZONTAL,
                                "at": corner, "mode": "point"},
        f"split-{VERTICAL}": {"cmd": "sketch.break", "sketch": uid, "curve": VERTICAL,
                              "at": corner, "mode": "point"},
    }
    ends = {}
    for case, command in routes.items():
        saved = os.path.join(work, f"{case}.mitcad")
        _, answer = run(options.cli, work, case, design, [command], query=query, save=saved)
        ends[case] = separated(case, baseline, feature(load(saved), SKETCH),
                               answer.get("joints", []), others)
        print(f"ok   {case}: {HORIZONTAL} keeps {CORNER}, {VERTICAL} ends at {ends[case]} at the "
              f"same place, constraints and dimensions as saved")
    end = ends["delete"]
    check(set(ends.values()) == {end}, f"the routes gave different new ends: {ends}")

    # Separated, each line's end drags away alone.
    opened = [corner[0] + 4.0, corner[1] - 3.0]
    lowered = [corner[0], corner[1] - 5.0]
    saved = os.path.join(work, "dragged.mitcad")
    run(options.cli, work, "dragged", design,
        [routes["delete"],
         {"cmd": "sketch.drag", "sketch": uid, "entity": CORNER, "to": opened},
         {"cmd": "sketch.drag", "sketch": uid, "entity": end, "to": lowered}],
        save=saved)
    dragged = feature(load(saved), SKETCH)
    top = at(baseline, TOP)
    check(math.dist(at(dragged, CORNER), opened) <= REACHED,
          f"dragged: {CORNER} is at {at(dragged, CORNER)}, not {opened}")
    check(abs(at(dragged, FAR)[1] - opened[1]) <= REACHED,
          f"dragged: {HORIZONTAL} is not horizontal: {FAR} at {at(dragged, FAR)}")
    check(math.dist(at(dragged, end), lowered) <= REACHED,
          f"dragged: {end} is at {at(dragged, end)}, not {lowered}")
    check(math.dist(at(dragged, TOP), [top[0], top[1] - 5.0]) <= REACHED,
          f"dragged: {TOP} is at {at(dragged, TOP)}, not 5 mm below {top}: {VERTICAL} keeps "
          "its x and its 20 mm")
    check(entities(dragged)[VERTICAL].get("end") == end
          and entities(dragged)[HORIZONTAL].get("start") == CORNER,
          f"dragged: the lines' ends changed: {entities(dragged)[HORIZONTAL]}, "
          f"{entities(dragged)[VERTICAL]}")
    print(f"ok   dragged: {CORNER} to {opened} alone, {end} 5 mm down alone")

    # Opened again: the ends stay apart where they were.
    resaved = os.path.join(work, "reopened.mitcad")
    _, answer = run(options.cli, work, "reopened", saved, [], query=query, save=resaved)
    reopened = feature(load(resaved), SKETCH)
    check(joints_without_corner(answer.get("joints", [])) == answer.get("joints", []),
          f"reopened: the corner is a joint again: {answer.get('joints')}")
    check(entities(reopened)[VERTICAL].get("end") == end,
          f"reopened: {VERTICAL} is {entities(reopened)[VERTICAL]}")
    for point in (CORNER, end, FAR, TOP):
        check(math.dist(at(reopened, point), at(dragged, point)) <= KEPT,
              f"reopened: {point} is at {at(reopened, point)}, not {at(dragged, point)}")
    print("ok   reopened: the ends stay apart")

    # Undo: the drag first (still separated), then the separation.
    saved = os.path.join(work, "undone.mitcad")
    run(options.cli, work, "undone", design,
        [routes["delete"],
         {"cmd": "sketch.drag", "sketch": uid, "entity": CORNER, "to": opened},
         {"cmd": "undo"},
         {"expect": {"query": query, "at": "joints", "none": {"point": CORNER}}},
         {"cmd": "undo"},
         {"expect": {"query": query, "at": "joints",
                     "some": {"point": CORNER, "curves": [HORIZONTAL, VERTICAL]}}}],
        save=saved)
    undone = feature(load(saved), SKETCH)
    check(entities(undone)[VERTICAL].get("end") == CORNER
          and sorted(entities(undone)) == sorted(entities(baseline)),
          f"undone: {VERTICAL} is {entities(undone)[VERTICAL]}, the entities "
          f"{sorted(entities(undone))}")
    check(math.dist(at(undone, CORNER), corner) <= REACHED,
          f"undone: {CORNER} is at {at(undone, CORNER)}, not {corner}")
    print("ok   undone: the drag, then the separation, one step each")
    return 0


if __name__ == "__main__":
    sys.exit(main())
