# SPDX-License-Identifier: MIT
"""Tangent between an arc and a projected spline on the reporter's design of
GitHub mitcad/Mitcad#2119 (mitcad#8057; never committed), with the real
kernel.

The design is in `github-2119/` under MITCAD_MITCAD_REPORTED, found by the
content id of the report's archive. Its Sketch8 (F16) has the arc c93, whose
end p94 the Coincident k1 holds on the X axis and whose end p95 the
Coincident k2 holds on the projected edge c1, a fixed spline of degree 9, at
a place inside it; 3 degrees of freedom. The report: Tangent of c93 and c1
was refused as taking no freedom away.

- As saved: `sketch.add_constraint` takes the Tangent with `check` and for
  good with the arc first, and with the spline first after an Undo. Each time
  the sketch has one Tangent and 2 degrees of freedom, k1, k2 and the two
  projected edges are as they were, and the arc's radius at p95 is square to
  the spline there.
- Saved with it and opened again, the same holds, also after p94 is dragged,
  after Undo and Redo, and after every feature is computed again; the
  sketch's links are those of the reported design.

Skipped when the folder or the design is not there.

  python3 sketch-tangent-spline-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "github-2119"
ARCHIVE = "2bece183"  # the report's archive
SKIP = "sketch tangent spline reported: skipped"

SKETCH = {"query": {"query": "sketch", "uid": "F16"}}
ARC, EDGE, OTHER_EDGE, END, FAR = "c93", "c1", "c59", "p95", "p94"
TOLERANCE = 1e-6


def tangent(a, b, **more):
    return dict({"cmd": "sketch.add_constraint", "sketch": "F16",
                 "constraint": {"type": "tangent", "a": a, "b": b}}, **more)


def by_id(items):
    return {item["id"]: item for item in items}


def spline_point(geometry, t):
    """The point of a spline at `t` (de Boor, with weights)."""
    degree, knots = geometry["degree"], geometry["knots"]
    control = geometry["control"]
    weights = geometry.get("weights") or [1.0] * len(control)
    span = degree
    while span < len(control) - 1 and t >= knots[span + 1]:
        span += 1
    d = [(control[i][0] * weights[i], control[i][1] * weights[i], weights[i])
         for i in range(span - degree, span + 1)]
    for r in range(1, degree + 1):
        for j in range(degree, r - 1, -1):
            i = span - degree + j
            low, high = knots[i], knots[i + degree - r + 1]
            k = (t - low) / (high - low)
            d[j] = tuple((1.0 - k) * a + k * b for a, b in zip(d[j - 1], d[j]))
    x, y, w = d[degree]
    return x / w, y / w


def contact(geometry, p):
    """How far `p` is from the spline, and the spline's unit direction at
    the place nearest it."""
    degree, knots = geometry["degree"], geometry["knots"]
    first, last = knots[degree], knots[len(geometry["control"])]

    def away(t):
        return math.dist(spline_point(geometry, t), p)

    count = 400
    step = (last - first) / count
    best = min(range(count + 1), key=lambda i: away(first + i * step))
    low = max(first, first + (best - 1) * step)
    high = min(last, first + (best + 1) * step)
    for _ in range(80):
        a, b = low + (high - low) / 3.0, high - (high - low) / 3.0
        if away(a) < away(b):
            high = b
        else:
            low = a
    t = 0.5 * (low + high)
    h = 1e-5 * (last - first)
    a, b = spline_point(geometry, max(first, t - h)), spline_point(geometry, min(last, t + h))
    length = math.dist(a, b)
    return away(t), ((b[0] - a[0]) / length, (b[1] - a[1]) / length)


def turned(answer):
    """The cosine of the angle between the arc's radius at p95 and the
    projected edge there."""
    entities = by_id(answer["entities"])
    p, c = entities[END]["at"], entities[entities[ARC]["center"]]["at"]
    gap, along = contact(entities[EDGE]["geometry"], p)
    check(gap <= TOLERANCE, f"{END} is {gap} mm off {EDGE}")
    radius = math.dist(p, c)
    return ((p[0] - c[0]) * along[0] + (p[1] - c[1]) * along[1]) / radius


def holds(case, before, after):
    """One Tangent more and one degree of freedom less than `before`, the
    rest of the sketch's relations as they were."""
    check(after.get("solved") is True and not after.get("error"),
          f"{case}: the sketch does not solve: {after.get('error')}")
    check(after.get("dof") == 2, f"{case}: {after.get('dof')} degrees of freedom, not 2")
    was, now = by_id(before["constraints"]), by_id(after["constraints"])
    for k in ("k1", "k2"):
        check(was[k] == now.get(k), f"{case}: {k} is {now.get(k)}, not {was[k]}")
    made = [c for k, c in now.items() if k not in was]
    check([c["type"] for c in made] == ["tangent"], f"{case}: added {made}")
    was, now = by_id(before["entities"]), by_id(after["entities"])
    for edge in (EDGE, OTHER_EDGE):
        old, new = was[edge]["geometry"]["control"], now[edge]["geometry"]["control"]
        check(len(old) == len(new) and all(math.dist(p, q) <= TOLERANCE for p, q in zip(old, new)),
              f"{case}: the projected edge {edge} moved")
    off = turned(after)
    check(abs(off) <= 1e-6, f"{case}: the arc is {math.degrees(math.asin(off)):.4f} degrees off {EDGE} at {END}")
    print(f"ok   {case}: 2 degrees of freedom, tangent at {END}")


def links(design):
    found = [f for f in load(design).get("features", []) if f.get("uid") == "F16"]
    check(len(found) == 1, "the design has no sketch F16")
    return found[0].get("projections")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(ARCHIVE,))
    if design is None:
        return 0

    saved = os.path.join(work, "tangent.mitcad")
    steps = [SKETCH, tangent(ARC, EDGE, check=True), SKETCH, tangent(ARC, EDGE), SKETCH,
             {"cmd": "undo"}, tangent(EDGE, ARC, check=True), tangent(EDGE, ARC), SKETCH]
    _, _, answers = run(options.cli, work, "added", design, steps, save=saved, answers=True)
    before = answers[0]
    check(before.get("dof") == 3, f"as saved: {before.get('dof')} degrees of freedom, not 3")
    check(abs(turned(before)) > 0.05, "as saved the arc is tangent already")
    check(answers[2]["constraints"] == before["constraints"], "the check changed the sketch")
    holds("arc first", before, answers[4])
    holds("spline first", before, answers[8])

    far = by_id(answers[8]["entities"])[FAR]["at"]
    steps = [SKETCH, {"cmd": "sketch.drag", "sketch": "F16", "entity": FAR, "to": [far[0] + 1.5, far[1]]}, SKETCH,
             {"cmd": "undo"}, {"cmd": "redo"}, SKETCH, {"cmd": "recompute", "all": True}, SKETCH]
    _, _, answers = run(options.cli, work, "opened", saved, steps, answers=True)
    for case, i in (("opened again", 0), ("dragged", 2), ("undone and redone", 5), ("computed again", 7)):
        holds(case, before, answers[i])
    moved = math.dist(by_id(answers[2]["entities"])[FAR]["at"], far)
    check(moved > 0.1, f"the drag moved {FAR} by {moved} mm")
    check(links(design) and links(saved) == links(design), "the sketch's links changed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
