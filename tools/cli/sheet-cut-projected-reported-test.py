# SPDX-License-Identifier: MIT
"""Sheet Cut Type Projected on the reporter's design of GitHub #1885
(mitcad#6262; never committed), with the real kernel.

The design lies in `github-1885/` under MITCAD_MITCAD_REPORTED, in the
report's archive (content id d4c57965), the design in it by its own content
id (77674f75), copied into the work folder. It holds three copies of one
bracket (4.75 mm thick, bend radius 8 mm, K 0.42: a flat top, a flange at
45 degrees and the bend between them, 50 wide), each with a slot of 6 mm
from x = -2 to a round end about x = -22 sketched over the flange, and each
cut by a chain of its own: the slot extruded as a surface, intersected into
a sketch on the flange's front (SheetCut1), its back (SheetCut2) or its
middle surface (SheetCut3), and a Sheet Cut of that sketch.

The checks, in one mitcad-cli run (volumes, and centres of mass within
0.0001 mm, which a cutout 0.003 mm off would miss):

- as saved: each chain's cut as its sketch lies on the flange, the part of
  the front's and the middle's past the bend's tangent line laid on the
  developed bend;
- each Sheet Cut edited to one projected cut of the slot's own sketch
  (Sketch2 onto the front, Sketch5 onto the back, Sketch8 onto the middle):
  the back's, which lies on the flange alone, takes exactly what its chain
  took; the front's and the middle's take the same on the flange and, in the
  bend, what the projection meets.

The numbers are integrals over the hits (`expected`): on the flange the
slot's area over cos 45 through the thickness, in the bend the angle where
x = -2 meets the surface's cylinder. Skipped when the folder or the design
is not there.

  python3 sheet-cut-projected-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys
from math import asin, cos, pi, sin, sqrt, tan

from reported_designs import check, feature, find_design, load, run

FOLDER = "github-1885"
ARCHIVE = "d4c57965"  # the report's archive
DESIGN = "77674f75"  # the design in it
SKIP = "sheet cut projected reported: skipped"

T, R, K, WIDTH, LEG = 4.75, 8.0, 0.42, 50.0, 50.0
OUTER = R + T
ANGLE = pi / 4
SETBACK = OUTER * tan(ANGLE / 2)
# The slot: x from its straight end to its round end's centre, its radius.
END, ROUND, HALF = -2.0, -22.0, 3.0

# Each chain: its cut, its sheet, the slot's sketch, the surface, the depth
# of that surface behind the front, the sheet's middle and the slot's middle
# along y, and how far the design moves the sheet along x afterwards.
CHAINS = [
    ("SheetCut1", "F3.b0", "Sketch2", "front", 0.0, 0.0, 0.0, 0.0),
    ("SheetCut2", "F12.b0", "Sketch5", "back", T, 100.0, 103.0, 200.0),
    ("SheetCut3", "F19.b0", "Sketch8", "middle", T / 2, 200.0, 203.0, 100.0),
]


def slab(x, z, length, along, inward, width, y):
    """A flat piece from (x, z) along a direction, the material inward."""
    middle = [x + along[0] * length / 2 + inward[0] * T / 2,
              z + along[1] * length / 2 + inward[1] * T / 2]
    return (length * width * T, middle[0], y, middle[1])


def wedge(start, end, width, y):
    """The bend's material from one angle to another, about its axis at
    x = SETBACK, z = -OUTER, the angle from straight up towards -x."""
    area = (OUTER ** 2 - R ** 2) / 2
    first = (OUTER ** 3 - R ** 3) / 3
    x = SETBACK - first * (cos(start) - cos(end)) / (area * (end - start))
    z = -OUTER + first * (sin(end) - sin(start)) / (area * (end - start))
    return ((end - start) * area * width, x, y, z)


def total(pieces, less):
    volume = sum(p[0] for p in pieces) - sum(p[0] for p in less)
    return volume, [(sum(p[0] * p[k] for p in pieces) - sum(p[0] * p[k] for p in less)) / volume
                    for k in (1, 2, 3)]


def expected(depth, sheet_y, slot_y, chain):
    """The volume and centre of the bracket with its slot, projected, or as
    the design's chain lays it on the developed bend."""
    s = sqrt(0.5)
    down, inward = (-s, -s), (s, -s)
    straight = LEG - SETBACK
    body = [slab(LEG, 0.0, straight, (-1.0, 0.0), (0.0, -1.0), WIDTH, sheet_y),
            wedge(0.0, ANGLE, WIDTH, sheet_y),
            slab(-SETBACK * s, -SETBACK * s, straight, down, inward, WIDTH, sheet_y)]
    # A place x on the surface is this far down the flange from the corner's
    # tangent line, straight through the thickness.
    tangent = SETBACK - (OUTER - depth) * sin(ANGLE)

    def on_flange(x):
        q = (tangent - x) / s
        return (-SETBACK * s + down[0] * q, -SETBACK * s + down[1] * q)

    top = min(END, tangent)
    start = on_flange(top)
    cut = [slab(*start, (top - ROUND) / s, down, inward, 2 * HALF, slot_y)]
    # The half ellipse of the round end: its centroid 4 r / (3 pi) past the
    # centre, stretched along the flange.
    area = pi * HALF ** 2 / 2 / s
    at = on_flange(ROUND - 4 * HALF / (3 * pi))
    cut.append((area * T, at[0] + inward[0] * T / 2, slot_y, at[1] + inward[1] * T / 2))
    if END > tangent:
        reach = ((END - tangent) / s / (R + K * T) if chain
                 else ANGLE - asin((SETBACK - END) / (OUTER - depth)))
        cut.append(wedge(ANGLE - reach, ANGLE, 2 * HALF, slot_y))
    return total(body, cut)


def expectations(chain):
    steps = []
    for name, body, _, _, depth, sheet_y, slot_y, moved in CHAINS:
        volume, centre = expected(depth, sheet_y, slot_y, chain)
        # (The chain's sketches hold the slot's intersection as the kernel
        # traced it: within 0.01 mm along the flange.)
        steps.append({"expect": {"feature": name, "body": body, "volume": volume, "tolerance": 1e-5,
                                 **({} if chain else {"status": "ok"})}})
        steps.append({"expect": {"body": body, "tolerance": 1e-4,
                                 "center": [centre[0] + moved, centre[1], centre[2]]}})
        steps.append({"expect": {"query": {"query": "sheet_state", "body": body},
                                 "result": {"status": "valid"}}})
    return steps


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
    steps = expectations(chain=True)
    for name, body, sketch, surface, *_ in CHAINS:
        cut = feature(stored, name)
        check(cut["type"] == "sheet_cut" and cut["body"] == body and "mode" not in cut,
              f"{name} is not the chain's Sheet Cut of {body}: {cut}")
        slot = feature(stored, sketch)["uid"]
        surfaces = [f for f in stored["features"] if f["type"] == "extrude"
                    and f["profiles"][0]["sketch"] == slot]
        check(len(surfaces) == 1, f"{sketch} is swept by {len(surfaces)} extrusions, not one")
        steps.append({"cmd": "edit_feature", "uid": cut["uid"], "def": {
            "type": "sheet_cut", "body": body, "mode": "projected", "surface": surface,
            "extent": {"type": "through_all"}, "flip": True, "profiles": surfaces[0]["profiles"]}})
    steps += expectations(chain=False)
    run(options.cli, work, "projected", design, steps)
    print("ok   three projected cuts in place of the three chains")
    return 0


if __name__ == "__main__":
    sys.exit(main())
