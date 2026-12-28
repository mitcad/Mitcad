# SPDX-License-Identifier: MIT
"""A Sweep of an airfoil between a straight path and one curved guide rail
that meet at the wing's tip (mitcad#7388) on the reporter's design of GitHub
#2018 (never committed), with the real kernel.

The design lies in `github-2018/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id 5b3f8b84), the design in it by its own content id
(cddfbe53). Its two sketches: F1, the airfoil of two fit-point splines c2 and
c17 on the YZ plane, and F2, on the XY plane, the line c3 from the airfoil's
end at the greatest Y to the tip and the fit-point spline c6 from its other
end to the same tip.

The sweep as reported (Path + Guide Rail, Chain Selection off, Square to
Path, Scale, New Body):

- at Distance 1 = 1 it previews and builds one valid solid of three faces that
  reaches the tip;
- at 0.9999 one valid solid of four faces, which ends short of the tip in a
  flat section;
- each has the volume, and sections parallel to the airfoil the areas, of the
  airfoil scaled at each X to the distance between the line and the spline,
  and holds the line's start and the spline's fit points;
- changed to 0.9999 and back, recomputed, saved and opened again the body is
  the same.

The expected values are worked out here, apart from the kernel: the splines
through the fit points by chord length with natural ends, as a sketch makes
them, and the airfoil's area between its two.

Skipped when the folder or the design is not there.

  python3 sweep-shared-tip-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "github-2018"
ARCHIVE = "5b3f8b84"  # the report's archive
DESIGN = "cddfbe53"  # the design in it
SKIP = "sweep shared tip reported: skipped"

REGION = "r{c2[c17,c17],c17[c2,c2]}"
SWEEP = "F3"
BODY = f"{SWEEP}.b0"
CLOSE = 1e-5  # relative: volumes and areas
ON_BODY = 1e-4  # mm: a curve's point off the body
SECTIONS = (0.05, 0.3, 0.6, 0.9, 0.99)  # of the way to the tip along X
PART = 0.9999
STEPS = 4000  # samples between two fit points


def spline(points):
    """The natural cubic spline through `points` with a knot at each by
    chord length: STEPS points between every two, and the last."""
    n = len(points)
    h = [math.dist(a, b) for a, b in zip(points, points[1:])]
    bends = []
    for axis in range(2):
        y = [p[axis] for p in points]
        diagonal, right = [1.0] * n, [0.0] * n
        for i in range(1, n - 1):
            below = h[i - 1] / diagonal[i - 1]
            upper = h[i - 1] if i > 1 else 0.0  # (the natural start bends nowhere)
            diagonal[i] = 2.0 * (h[i - 1] + h[i]) - below * upper
            right[i] = 6.0 * ((y[i + 1] - y[i]) / h[i] - (y[i] - y[i - 1]) / h[i - 1]) - below * right[i - 1]
        bend = [0.0] * n
        for i in range(n - 2, 0, -1):
            bend[i] = (right[i] - h[i] * bend[i + 1]) / diagonal[i]
        bends.append(bend)
    curve = []
    for i in range(n - 1):
        for k in range(STEPS):
            b = k / STEPS
            a = 1.0 - b
            curve.append([a * points[i][c] + b * points[i + 1][c]
                          + ((a ** 3 - a) * bends[c][i] + (b ** 3 - b) * bends[c][i + 1]) * h[i] ** 2 / 6.0
                          for c in range(2)])
    curve.append(list(points[-1]))
    return curve


def curve_points(sketch, curve):
    """The fit points of a spline, or the ends of a line."""
    entities = {e["id"]: e for e in sketch["entities"]}
    entity = entities[curve]
    ids = entity["points"] if entity["type"] == "fitted_spline" else [entity["start"], entity["end"]]
    return [entities[i]["at"] for i in ids]


def under(curve):
    return sum((b[0] - a[0]) * (a[1] + b[1]) / 2.0 for a, b in zip(curve, curve[1:]))


class Wing:
    """The airfoil's area and, along X, the distance from the line to the
    rail as a share of that at the airfoil."""

    def __init__(self, design):
        airfoil, plan = design["features"][:2]
        self.area = abs(under(spline(curve_points(airfoil, "c2"))) - under(spline(curve_points(airfoil, "c17"))))
        self.rail = spline(curve_points(plan, "c6"))
        entities = {e["id"]: e for e in plan["entities"]}
        # The line's start, the rail's fit points and, last, the tip.
        self.points = [entities["c3"]["start"]] + entities["c6"]["points"]
        self.root, self.tip = curve_points(plan, "c3")
        self.chord = self.across(self.rail[0])

    def path_y(self, x):
        return self.root[1] + (self.tip[1] - self.root[1]) * x / self.tip[0]

    def across(self, point):
        return self.path_y(point[0]) - point[1]

    def section(self, x):
        k = next(i for i, p in enumerate(self.rail) if p[0] >= x)
        a, b = self.rail[k - 1], self.rail[k]
        s = (x - a[0]) / (b[0] - a[0])
        return self.area * ((self.across(a) + s * (self.across(b) - self.across(a))) / self.chord) ** 2

    def volume(self, share):
        end = share * self.tip[0]
        total, last = 0.0, (0.0, 1.0)
        for point in self.rail:
            if point[0] > end:
                return self.area * total + (end - last[0]) * (self.area * last[1] + self.section(end)) / 2.0
            here = (point[0], (self.across(point) / self.chord) ** 2)
            total += (here[0] - last[0]) * (here[1] + last[1]) / 2.0
            last = here
        return self.area * total


def close(value, expected):
    return isinstance(value, (int, float)) and abs(value - expected) <= CLOSE * expected


def sweep(distance):
    extent = {"type": "full"} if distance == 1 else {"type": "partial", "fraction": distance}
    return {"type": "sweep", "profiles": [{"sketch": "F1", "region": REGION}],
            "path": {"sketch": "F2", "curves": ["c3"], "chain": False},
            "guide_rail": {"sketch": "F2", "curves": ["c6"], "chain": False},
            "rail_point": "plane", "profile_scaling": "scale", "extent": extent, "operation": "new_body"}


def questions(wing, distance):
    """What is asked of the body: its check, its volume, its sections, and
    how far the line's start, the rail's fit points and the tip (the
    sketch's points) lie from it."""
    asked = [{"query": "check_geometry", "bodies": [BODY], "gap": 0, "small": 0, "intersections": True},
             {"query": "properties", "bodies": [BODY]}]
    asked += [{"query": "section", "plane": {"origin": [x * wing.tip[0], 0, 0], "normal": [1, 0, 0]},
               "bodies": [BODY]} for x in SECTIONS]
    asked += [{"query": "measure", "a": {"sketch": "F2", "point": p}, "b": {"body": BODY}} for p in wing.points]
    return asked


def check_body(case, wing, distance, answers):
    checked, properties = answers[:2]
    body = checked["bodies"][0]
    faces = 3 if distance == 1 else 4
    check(body.get("valid") is True and body.get("kind") == "solid" and body.get("faces") == faces,
          f"{case}: not one valid solid of {faces} faces: {body}")
    invalid = [f for f in checked.get("findings", []) if f.get("severity") == "invalid"]
    check(not invalid, f"{case}: invalid findings: {invalid[:3]}")
    volume, expected = properties["bodies"][0]["volume"], wing.volume(distance)
    check(close(volume, expected), f"{case}: the volume is {volume} mm3, not {expected}")
    for x, answer in zip(SECTIONS, answers[2:]):
        expected = wing.section(x * wing.tip[0])
        check(close(answer.get("area"), expected),
              f"{case}: the section {x} of the way is {answer.get('area')} mm2, not {expected}")
    off = [a["between"]["distance"] for a in answers[2 + len(SECTIONS):]]
    check(max(off[:-1]) <= ON_BODY, f"{case}: the line's start or fit points of the rail lie off the body: {off}")
    if distance == 1:
        check(off[-1] <= ON_BODY, f"{case}: the tip lies {off[-1]} mm off the body")
    else:
        # (The end's plane is this far before the tip, and the end not behind it.)
        gap = (1.0 - distance) * wing.tip[0]
        check(off[-1] >= gap - ON_BODY, f"{case}: the body ends {off[-1]} mm from the tip, not {gap} at least")
    print(f"ok   {case}: one valid solid of {faces} faces, {volume:.3f} mm3, its sections on both curves")
    return volume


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
    check([(f.get("uid"), f.get("type")) for f in stored["features"]] == [("F1", "sketch"), ("F2", "sketch")],
          f"the design is not the reported two sketches: {[f.get('name') for f in stored['features']]}")
    wing = Wing(stored)

    built = {"expect": {"feature": SWEEP, "status": "ok", "bodies": 1}}
    cases = [("whole", 1, [{"preview": {"cmd": "add_feature", "def": sweep(1)}},
                           {"cmd": "add_feature", "def": sweep(1)}, built]),
             ("in part", PART, [{"preview": {"cmd": "edit_feature", "uid": SWEEP, "def": sweep(PART)}},
                                {"cmd": "edit_feature", "uid": SWEEP, "def": sweep(PART)}, built]),
             ("whole again", 1, [{"cmd": "edit_feature", "uid": SWEEP, "def": sweep(1)},
                                 {"cmd": "recompute", "all": True}, built])]
    steps, places = [], []
    for case, distance, own in cases:
        steps += own
        asked = [{"query": q} for q in questions(wing, distance)]
        places.append((len(steps), len(steps) + len(asked)))
        steps += asked
    saved = os.path.join(work, "swept.mitcad")
    answers = run(options.cli, work, "sweep", design, steps, answers=True, save=saved)[2]
    volumes = [check_body(case, wing, distance, answers[first:last])
               for (case, distance, _), (first, last) in zip(cases, places)]
    reopened = run(options.cli, work, "reopened", saved, [{"cmd": "recompute", "all": True}, built],
                   query=questions(wing, 1))[1]
    volumes.append(check_body("opened again", wing, 1, reopened))
    check(max(abs(v - volumes[0]) for v in volumes[2:]) <= 1e-9 * volumes[0],
          f"the whole sweep is not the same after an edit and when opened again: {volumes}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
