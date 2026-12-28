# SPDX-License-Identifier: MIT
"""The headstock's profile in the reporter's sketch of MitCad Cloud report
2594 (mitcad#7298; never committed), with the real kernel.

The design is in `cloud-2594/` under MITCAD_MITCAD_REPORTED, found by its
content id and copied into the work folder. Its one feature, Sketch1 (F1),
draws a guitar's neck and headstock with lines, arcs and splines; two
splines run tangent into each other at both ends of the headstock's inner
edge, and the headstock bounded no region although Open Ends counted 0.

The checks, by mitcad-cli run on the design:

- the sketch has the headstock as one region with its six round holes, the
  neck's two regions, the one between the neck's end and the splines, and
  the six holes, and no open end (nor a lost loop, which `open_ends` lists
  too);
- Extrude takes the headstock's region: a valid solid of its area times the
  height, and the neck's region beside it another.

Skipped when the folder or the design is not there.

  python3 headstock-profile-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, find_design, run

FOLDER = "cloud-2594"
DESIGN = "13d38d0f"
SKIP = "headstock profile reported: skipped"

SKETCH = "F1"
HOLE = 25.0 * math.pi  # a tuner's hole, 10 mm across
HEADSTOCK = 9923.044425 - 6.0 * HOLE
NECK = 15598.255998
# Every region's area: the splines' ends, the neck's two and the headstock.
AREAS = sorted([HOLE] * 6 + [630.640941, 7970.554114, HEADSTOCK, NECK])
HEIGHT = 5.0


def region_of(regions, area):
    """The key of the one region of this area."""
    keys = [r["key"] for r in regions if abs(r["area"] - area) <= 1e-2]
    check(len(keys) == 1, f"{len(keys)} regions of {area} mm2: {[(r['key'], r['area']) for r in regions]}")
    return keys[0]


def extrude(region):
    return {"cmd": "add_feature", "def": {
        "type": "extrude", "profiles": [{"sketch": SKETCH, "region": region}],
        "extent": {"type": "distance", "distance": HEIGHT}, "operation": "new_body"}}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return 0

    _, sketch = run(options.cli, work, "sketch", design, [], query={"query": "sketch", "uid": SKETCH})
    regions = sketch["regions"]
    areas = sorted(r["area"] for r in regions)
    check(len(areas) == len(AREAS) and all(abs(a - b) <= 1e-2 for a, b in zip(areas, AREAS)),
          f"the regions' areas are {areas}; expected {AREAS}")
    check(sketch["open_ends"] == [], f"open ends: {sketch['open_ends']}")
    headstock = region_of(regions, HEADSTOCK)
    loops = next(r["loops"] for r in regions if r["key"] == headstock)
    check(len(loops) == 7 and len(loops[0]) == 7,
          f"the headstock's outline and holes: {[len(loop) for loop in loops]} curves")
    print("ok   the headstock is one region with its six holes, the neck's regions beside it, nothing open")

    steps = [extrude(headstock), extrude(region_of(regions, NECK)),
             {"expect": {"bodies": 2}},
             {"expect": {"body": "F2.b0", "volume": HEADSTOCK * HEIGHT, "tolerance": 1e-5}},
             {"expect": {"body": "F3.b0", "volume": NECK * HEIGHT, "tolerance": 1e-5}},
             {"expect": {"query": {"query": "check_geometry", "bodies": ["F2.b0", "F3.b0"], "intersections": False},
                         "result": {"bodies": [{"valid": True}, {"valid": True}]}}}]
    run(options.cli, work, "extrude", design, steps)
    print("ok   Extrude takes the headstock and the neck, each a valid solid")
    return 0


if __name__ == "__main__":
    sys.exit(main())
