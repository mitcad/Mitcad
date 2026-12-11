# SPDX-License-Identifier: MIT
"""Sketch Chamfer and Sketch Fillet on the rectangle of the reporter's design
of MitCad Cloud report #1545 (mitcad#4086; never committed), with the real
kernel.

The design is the report's in `cloud-1545/` under MITCAD_MITCAD_REPORTED,
found by its content id or by the id of the report's archive that holds it,
copied into the work folder. Its Sketch1 (F1) has a 166 x 93 rectangle: the
lines c597 (bottom), c598 (right), c599 (top) and c600 (left) sharing the
corners p601 to p604, its width and height dimensioned, centred by a
construction diagonal. A point is held at the middle of every side: p5 and
p6 (bottom and top), the ends of a vertical construction axis that two
slots are symmetric about, and p608 and p609 (left and right), the ends of
a horizontal construction centre line. The report: chamfering the corners
was refused for conflicting constraints; the Midpoint constraints stayed on
the trimmed lines, so their points had to move.

Each case runs mitcad-cli on the design as saved with one command and asks
for the sketch:

- Sketch Chamfer (Equal Distance 5 mm) of the corner of c597 and c600, and
  of all four corners in one step;
- Sketch Fillet (5 mm) of that corner, and of all four corners.

Each succeeds; the sketch solves, keeps its degrees of freedom, and every
point it had is where it was (the axis's and the centre line's ends among
them, and the slots); the Midpoint constraints of the trimmed lines are on
construction lines between the kept corners.

Skipped when the folder or the design is not there.

  python3 sketch-chamfer-midpoints-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-1545"
DESIGN = "25acd751"  # the design in the report's archive
ARCHIVE = "35ad49d8"  # the report's archive
SKIP = "sketch chamfer midpoints reported: skipped"

SKETCH = {"query": "sketch", "uid": "F1"}
SIDES = ["c597", "c598", "c599", "c600"]
# The Midpoint constraints on the sides: the constraint, its point, its line.
MIDPOINTS = [("k356", "p5", "c597"), ("k334", "p609", "c598"),
             ("k355", "p6", "c599"), ("k333", "p608", "c600")]
TOLERANCE = 1e-6


def points(answer):
    return {e["id"]: e["at"] for e in answer["entities"] if e.get("type") == "point"}


def constraints(answer):
    return {c["id"]: c for c in answer["constraints"]}


def unmoved(case, before, after):
    """The sketch solved with its degrees of freedom, every point it had
    where it was."""
    check(after.get("solved") is True, f"{case}: the sketch does not solve: {after.get('error')}")
    check(after.get("dof") == before.get("dof"),
          f"{case}: {after.get('dof')} degrees of freedom, not {before.get('dof')}")
    was, now = points(before), points(after)
    for point, at in was.items():
        check(point in now, f"{case}: {point} is gone")
        moved = max(abs(now[point][i] - at[i]) for i in range(2))
        check(moved <= TOLERANCE, f"{case}: {point} moved from {at} to {now[point]}")


def kept(case, answer, trimmed):
    """The Midpoint constraints of the `trimmed` lines are on construction
    lines; the others on their lines."""
    found = constraints(answer)
    entities = {e["id"]: e for e in answer["entities"]}
    for k, point, line in MIDPOINTS:
        c = found.get(k)
        check(c is not None and c["type"] == "midpoint" and c["point"] == point,
              f"{case}: {k} is {c}")
        if line in trimmed:
            side = entities.get(c["curve"], {})
            check(c["curve"] not in SIDES and side.get("construction") is True,
                  f"{case}: {k} is on {c['curve']} ({side})")
        else:
            check(c["curve"] == line, f"{case}: {k} is on {c['curve']}, not {line}")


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
    sketches = [f for f in stored.get("features", []) if f.get("uid") == "F1"]
    check(len(sketches) == 1 and sketches[0].get("type") == "sketch",
          "the design has no sketch F1")
    ids = {e["id"] for e in sketches[0]["entities"]}
    check(set(SIDES) <= ids, f"Sketch1 has no rectangle {SIDES}")

    _, before = run(options.cli, work, "saved", design, [], query=SKETCH)
    check(before.get("solved") is True, f"as saved the sketch does not solve: {before.get('error')}")
    kept("as saved", before, [])

    corner = {"sketch": "F1", "a": "c597", "b": "c600"}
    whole = {"sketch": "F1", "curves": SIDES}
    cases = [
        ("chamfer-one", dict(corner, cmd="sketch.chamfer", distance=5), ["c597", "c600"]),
        ("chamfer-four", dict(whole, cmd="sketch.chamfer", distance=5), SIDES),
        ("fillet-one", dict(corner, cmd="sketch.fillet", radius=5), ["c597", "c600"]),
        ("fillet-four", dict(whole, cmd="sketch.fillet", radius=5), SIDES),
    ]
    for case, step, trimmed in cases:
        _, after = run(options.cli, work, case, design, [step], query=SKETCH)
        unmoved(case, before, after)
        kept(case, after, trimmed)
        print(f"ok   {case}: solved, {after.get('dof')} degrees of freedom, nothing moved")
    return 0


if __name__ == "__main__":
    sys.exit(main())
