# SPDX-License-Identifier: MIT
"""A round profile turned along a helix with its turns apart, and the same
with the turns overlapping and rounded, on the reported designs of MitCad
Cloud report #2714 (mitcad#7825; never committed).

The designs are the reporter's in `cloud-2714/` under MITCAD_MITCAD_REPORTED,
found by their content ids: one in the report's archive (Helix1, a circle of
0.25 in 6 in from Z, 3 turns of 0.625 in), one beside it (3 turns of 0.125 in
of the same circle, so the turns overlap, and Fillet1 of 0.125 in on two of
the edges between them). The report: beyond one turn the helix showed no
side. The shape was right, its preview's mesh was kept unfinished
(app.preview_meshing, tools/ui-helix-side-reported-test.sh); this test holds
the shape to its size:

- 3 turns as reported, 1, 2.5 and half a turn, and the pair the report
  writes (a circle of 0.125 in at 0.25 in a turn): one valid solid of three
  faces, its volume the circle's area times the way of its centre round the
  axis, its centre of mass at half its rise (1.875 in for the reported 3
  turns);
- the overlapping design: one valid solid, Fillet1 on its two edges.

Skipped when the folder or a design is not there.

  python3 helix-turns-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, feature, find_design, load, run_cases

FOLDER = "cloud-2714"
SPACED = "0e3d5b19"  # the design in the report's archive
OVERLAPPING = "f1fb4234"  # the design beside it
SKIP = "helix turns reported: skipped"

INCH = 25.4
RADIUS = 6 * INCH  # of the circle's centre round Z


def spaced(turns, diameter, pitch):
    """The steps that give Helix1 these sizes (inches) and check its body."""
    r = diameter * INCH / 2
    angle = 2 * math.pi * turns
    # The circle stays in a plane through the axis (Pappus).
    volume = math.pi * r * r * RADIUS * angle
    # Its centre of mass: over a slice, r^2 dA against r dA is this radius.
    out = (RADIUS * RADIUS + r * r / 4) / RADIUS
    centre = [out * math.sin(angle) / angle, out * (1 - math.cos(angle)) / angle, pitch * INCH * turns / 2]
    return [
        {"cmd": "set_parameter", "name": "d1", "expression": f"{diameter} in"},
        {"cmd": "set_parameter", "name": "d3", "expression": f"{pitch} in"},
        {"cmd": "set_parameter", "name": "d4", "expression": f"{turns}"},
        {"expect": {"feature": "Helix1", "status": "ok"}},
        {"expect": {"bodies": 1}},
        {"expect": {"body": "F2.b0", "faces": 3, "has_face": "F2:side(c1)", "volume": volume, "tolerance": 1e-4}},
        {"expect": {"body": "F2.b0", "center": centre, "tolerance": 0.01}},
        valid(),
    ]


def valid():
    return {"expect": {"query": {"query": "check_geometry", "bodies": ["F2.b0"], "intersections": False},
                       "result": {"bodies": [{"kind": "solid", "valid": True}]}}}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)

    apart = find_design(os.path.join(work, "spaced"), FOLDER, SKIP, ids=(SPACED,))
    overlapping = find_design(os.path.join(work, "overlapping"), FOLDER, SKIP, ids=(OVERLAPPING,))
    if apart is None or overlapping is None:
        return 0

    run_cases(options.cli, os.path.dirname(apart), "spaced", apart, [
        ("3 turns, as reported", spaced(3, 0.25, 0.625)),
        ("1 turn", spaced(1, 0.25, 0.625)),
        ("2.5 turns", spaced(2.5, 0.25, 0.625)),
        ("half a turn", spaced(0.5, 0.25, 0.625)),
        ("the pair the report writes", spaced(3, 0.125, 0.25)),
    ])
    print("ok   turns apart: valid solids of the asked rise and volume")

    fillet = feature(load(overlapping), "Fillet1")
    check(len(fillet.get("edges", [])) == 2, f"Fillet1 has {len(fillet.get('edges', []))} edges, not 2")
    run_cases(options.cli, os.path.dirname(overlapping), "overlapping", overlapping, [
        ("overlapping turns, rounded", [
            {"expect": {"feature": "Helix1", "status": "ok"}},
            {"expect": {"feature": "Fillet1", "status": "ok"}},
            {"expect": {"bodies": 1}},
            valid(),
        ]),
    ])
    print("ok   overlapping turns: one valid solid, rounded on its two edges")
    return 0


if __name__ == "__main__":
    sys.exit(main())
