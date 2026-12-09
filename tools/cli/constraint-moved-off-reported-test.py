# SPDX-License-Identifier: MIT
"""Constraint rows a later Move moves off, on the reporter's design of MitCad
Cloud report #1361 (mitcad#3763, after mitcad#3727; never committed), with
the real kernel.

The design is the reporter's `design.mitcad` in `cloud-1361/` under
MITCAD_MITCAD_REPORTED, found by its content id or by the id of the report's
archive that holds it, copied into the work folder. Frame:1 (O1, component
C1, active) holds two square tubes derived from the same library profile,
500 long along their own z: O2 (DerivedComponent1, F1) and O5
(DerivedComponent4, F4). Move1 (F8) moves O2; Constraint1 (F6) aligns a
side face of O2 with the same side face of O5, the same way round (the
tubes lined up on a plane); Constraint2 (F7) holds a side face of O2 500 mm
(d6) from the opposite side face of O5, facing it (the tubes 500 mm apart);
Move2 (F9), after both, moves O2 by 145 mm in x and -200 mm in y, across
both rows. The report: after Move2 the other tube stays where it is and
the constraints show no warning.

The checks, each by mitcad-cli run on the design:

- as saved: Move2 keeps its effect (O2 is where Move2 puts it, O5 where it
  was), both sets warn, each row does not hold and is marked with Move2
  (`moved_off_by`), its one warning in words without names or coordinates,
  the moved tube (`O1/O2`) its place; the timeline shows both sets with a
  warning and the Moves healthy;
- Move2 suppressed: both sets healthy, the tubes where the sets place them;
- Move2 edited to move O2 along z, the direction both rows leave free: both
  sets healthy; edited to move it along x alone: Constraint1 healthy,
  Constraint2 marked; undone, both marked again.

Skipped when the folder or the design is not there.

  python3 constraint-moved-off-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, feature, find_design, load, run

FOLDER = "cloud-1361"
DESIGN = "e5a87ed9"  # design.mitcad
ARCHIVE = "c5738eab"  # the report's archive
SKIP = "constraint moved off reported: skipped"

SETS = {"F6": "Constraint1", "F7": "Constraint2"}
MOVE2 = "F9"
MOVED = "O2"
OTHER = "O5"
PLACE = "O1/O2"
MESSAGE = ("row 1 (align) no longer holds: Move2, later in the timeline, moves a component it "
           "constrains, and a constraint does not follow the moves after it")
JOINTS = {"query": "joints"}
TOLERANCE = 1e-6


def sets_of(case, answer):
    """The design's two constraint sets of a `joints` answer by uid."""
    found = {s["uid"]: s for s in answer.get("constraints", [])}
    check(set(found) == set(SETS), f"{case}: the constraint sets are {sorted(found)}")
    for uid, name in SETS.items():
        check(found[uid]["name"] == name, f"{case}: {uid} is {found[uid]['name']}")
    return found


def healthy(case, answer, uids=SETS):
    sets = sets_of(case, answer)
    for uid in uids:
        s = sets[uid]
        check(s.get("status") == "ok", f"{case}: {SETS[uid]} is {s.get('status')}: {s}")
        check(s.get("solved") is True, f"{case}: {SETS[uid]} not solved: {s}")
        for row in s["rows"]:
            check(row.get("holds") is True, f"{case}: a row of {SETS[uid]} does not hold: {s}")
            check(row.get("moved_off_by") is None, f"{case}: {SETS[uid]} is marked: {s}")
        check(not s.get("notices"), f"{case}: {SETS[uid]} has notices: {s}")


def moved_off(case, answer, uids=SETS):
    sets = sets_of(case, answer)
    for uid in uids:
        s = sets[uid]
        name = SETS[uid]
        check(s.get("status") == "warning", f"{case}: {name} is {s.get('status')}: {s}")
        check(s.get("solved") is False, f"{case}: {name} is solved: {s}")
        check(len(s["rows"]) == 1, f"{case}: {name} has {len(s['rows'])} rows")
        row = s["rows"][0]
        check(row.get("holds") is False, f"{case}: {name}'s row holds: {s}")
        check(row.get("moved_off_by") == MOVE2,
              f"{case}: {name}'s row is marked with {row.get('moved_off_by')}, not {MOVE2}")
        notices = s.get("notices") or []
        check(len(notices) == 1, f"{case}: {name} has {len(notices)} notices: {s}")
        notice = notices[0]
        check(notice.get("level") == "warning", f"{case}: {name}'s notice: {notice}")
        message = notice.get("message", "")
        check(message == MESSAGE, f"{case}: {name}'s warning is {message!r}")
        # No component names and no coordinates in what a person reads.
        for word in ("HSS", "Frame", "145", "200", "O2"):
            check(word not in message, f"{case}: {name}'s warning names {word}: {message}")
        check(notice.get("places") == [{"kind": "occurrence", "path": PLACE}],
              f"{case}: {name}'s warning's places are {notice.get('places')}")


def worlds(case, answer):
    """The translations of the two tubes in the design, from a `components`
    answer's occurrence tree."""
    found = {}

    def walk(nodes):
        for node in nodes:
            world = node["world"]
            found[node["uid"]] = [world[i][3] for i in range(3)]
            walk(node.get("children", []))

    walk(answer["occurrences"])
    check(MOVED in found and OTHER in found, f"{case}: the tubes are not placed: {sorted(found)}")
    return found[MOVED], found[OTHER]


def near(a, b):
    return all(abs(x - y) <= TOLERANCE for x, y in zip(a, b))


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
    names = [f.get("name") for f in stored.get("features", [])]
    check(names == ["DerivedComponent1", "DerivedComponent4", "Plane1", "Move1", "Constraint1",
                    "Constraint2", "Move2"], f"the design's features are {names}")
    move2 = feature(stored, "Move2")
    check(move2["uid"] == MOVE2 and move2["occurrences"] == [MOVED],
          f"Move2 is {move2}")
    check([row[3] for row in move2["transform"]["matrix"]] == [145.0, -200.0, 0.0],
          f"Move2 moves by {move2['transform']}")

    # As saved: both sets marked with Move2, which keeps its effect.
    statuses = [{"expect": {"feature": "Move1", "status": "ok"}},
                {"expect": {"feature": "Move2", "status": "ok"}},
                {"expect": {"feature": "Constraint1", "status": "warning",
                            "error_contains": "no longer holds"}},
                {"expect": {"feature": "Constraint2", "status": "warning",
                            "error_contains": "no longer holds"}}]
    _, answer = run(options.cli, work, "saved", design, statuses, query=JOINTS)
    moved_off("as saved", answer)
    _, answer = run(options.cli, work, "saved-timeline", design, [],
                    query={"query": "timeline"})
    timeline = {f["name"]: f for f in answer["features"]}
    for name in SETS.values():
        check(timeline[name]["status"] == "warning" and timeline[name]["level"] == "warning",
              f"the timeline shows {name} as {timeline[name]}")
    for name in ("Move1", "Move2"):
        check(timeline[name]["status"] == "ok", f"the timeline shows {name} as {timeline[name]}")
    _, answer = run(options.cli, work, "saved-placements", design, [],
                    query={"query": "components"})
    moved, other = worlds("as saved", answer)
    print(f"ok   as saved: both sets warn, marked with Move2 (the moved tube at {moved}, "
          f"the other at {other})")

    # Move2 suppressed: the sets place the tubes where both rows hold.
    suppressed = [{"cmd": "suppress_feature", "uid": MOVE2, "suppressed": True},
                  {"expect": {"feature": "Constraint1", "status": "ok"}},
                  {"expect": {"feature": "Constraint2", "status": "ok"}}]
    _, answer = run(options.cli, work, "suppressed", design, suppressed, query=JOINTS)
    healthy("Move2 suppressed", answer)
    _, answer = run(options.cli, work, "suppressed-placements", design, suppressed,
                    query={"query": "components"})
    before, other_before = worlds("Move2 suppressed", answer)
    # Move2 keeps its effect: nothing is moved back, the other tube stays.
    check(near(other, other_before), f"the other tube is at {other}, not {other_before}")
    shifted = [before[0] + 145.0, before[1] - 200.0, before[2]]
    check(near(moved, shifted), f"the moved tube is at {moved}, not {shifted}")
    print("ok   Move2 suppressed: both sets healthy; Move2 moves the tube by (145, -200, 0)")

    # Move2 along z, which neither row holds: healthy.
    def edited(x, y, z):
        return {"cmd": "edit_feature", "uid": MOVE2,
                "def": {"type": "move_occurrence", "occurrences": [MOVED],
                        "transform": {"type": "free",
                                      "matrix": [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y],
                                                 [0.0, 0.0, 1.0, z]]}}}

    _, answer = run(options.cli, work, "along-z", design, [edited(0.0, 0.0, 145.0)],
                    query=JOINTS)
    healthy("Move2 along z", answer)
    print("ok   Move2 along z: both sets healthy")

    # Along x alone: the lined-up faces still hold, the spacing does not;
    # undone, both marked again.
    along_x = [edited(145.0, 0.0, 0.0),
               {"expect": {"feature": "Constraint1", "status": "ok"}},
               {"expect": {"feature": "Constraint2", "status": "warning",
                           "error_contains": "no longer holds"}}]
    _, answer = run(options.cli, work, "along-x", design, along_x, query=JOINTS)
    healthy("Move2 along x", answer, uids=["F6"])
    moved_off("Move2 along x", answer, uids=["F7"])
    _, answer = run(options.cli, work, "along-x-undone", design, along_x + [{"cmd": "undo"}],
                    query=JOINTS)
    moved_off("the edit undone", answer)
    print("ok   Move2 along x: Constraint1 healthy, Constraint2 marked; undone, both marked")
    return 0


if __name__ == "__main__":
    sys.exit(main())
