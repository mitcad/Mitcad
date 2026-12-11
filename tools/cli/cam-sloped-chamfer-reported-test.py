# SPDX-License-Identifier: MIT
"""2D Chamfer along a sloped edge chain on the reporter's design of MitCad
Cloud report #1463 (mitcad#4157; never committed).

The design is in `cloud-1463/` under MITCAD_MITCAD_REPORTED, found by its
content id (the first 8 hex digits of its SHA-256) or by the report's
archive's, copied into the work folder. Body1 (F2.b0) has a ramp (Extrude7,
from Z14 up to Z20, the top's height) beside a wall; the ramp's edges along
the wall are a line (Z14 to Z19.6) and an ellipse on the wall's rounding
(Z19.6 to Z20), tangent to each other: one sloped edge chain. Its CAM setup
has a 4 mm chamfer mill of 45 degrees (tool 9).

The checks, each by mitcad-cli run on the design (nothing saved), with the
setup's operations taken out and a 2D Chamfer of the two edges, 0.5 mm
wide, cut outside, added in their place:

- its toolpath generates (the cone checked against the setup's bodies
  along the whole chain, refused in words otherwise): its cutting moves
  rise along the chain, the tip at the lower end the chamfer's depth below
  Z14 and at the upper end below Z20 (in the design's coordinates);
- the stock simulation of it cuts the part only where the chamfer is: every
  gouge the simulation reports (the part cut into: the chamfer itself, as
  the design has no chamfer there) lies within the cone's reach of the
  path at the chamfer's height and no deeper than the chamfer reaches down
  the wall, so the faces beside the edge are not cut into.

Skipped when the folder or the design is not there.

  python3 cam-sloped-chamfer-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

from reported_designs import check, find_design, load, run

FOLDER = "cloud-1463"
DESIGN = "b21ca05e"  # the design in the report's archive
ARCHIVE = "48233b86"  # the report's archive
SKIP = "cam sloped chamfer reported: skipped"

BODY = "F2.b0"
RAMP = "F23:side(c1[c9,c10])#1"
LINE = "E{" + RAMP + "|F2:side(c53[c48,c59])}"
ELLIPSE = "E{" + RAMP + "|F2:side(c59[c53,c58])}"
SETUP = 112
TOOL = 9  # CM 4.0mm: a chamfer mill, 45 degrees included, sharp
WIDTH = 0.5
HALF = math.radians(45.0 / 2.0)
TIP_OFFSET = 0.5  # the default for a sharp tip
OFFSET = TIP_OFFSET * math.tan(HALF)  # the center from the edge
DEPTH = WIDTH / math.tan(HALF) + TIP_OFFSET  # the tip below a level edge
LOW, HIGH = 14.0, 20.0  # the chain's ends' heights
RESOLUTION = 0.1  # the simulation's grid (mm)


def model_point(work, p):
    """A point in work coordinates placed in the design's."""
    return [work["origin"][k] + p[0] * work["x"][k] + p[1] * work["y"][k] + p[2] * work["z"][k]
            for k in range(3)]


def plan_distance(p, a, b):
    """The distance in plan (X, Y) from p to the segment a-b."""
    dx, dy = b[0] - a[0], b[1] - a[1]
    length = dx * dx + dy * dy
    t = 0.0 if length == 0.0 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length))
    return math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy)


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
    setups = [s for s in stored.get("cam", {}).get("setups", []) if s.get("id") == SETUP]
    check(len(setups) == 1, f"the design has no CAM setup {SETUP}")
    tools = [t for m in stored["cam"].get("machines", []) for t in
             (m.get("tools", {}).get("tools", []) if isinstance(m, dict) else [])
             if t.get("number") == TOOL]
    check(tools and tools[0].get("shape", {}).get("kind") == "chamfer",
          f"tool {TOOL} is not the chamfer mill: {tools}")

    steps = [{"cmd": "cam_operation_delete", "operation": op["id"]}
             for op in setups[0].get("operations", [])]
    steps.append({"cmd": "cam_operation_add", "setup": SETUP, "operation": {
        "name": "Sloped chamfer",
        "kind": {"type": "chamfer_2d", "side": "outside", "width": WIDTH},
        "tool": TOOL,
        "inputs": [{"kind": "edges", "body": BODY, "edges": [LINE, ELLIPSE], "occurrence": "O1"}]}})

    # The toolpath: generated, rising along the chain.
    _, answer = run(options.cli, work, "toolpath", design, steps,
                    query={"query": "cam_toolpaths", "setup": SETUP})
    ops = answer.get("operations", [])
    check(len(ops) == 1, f"the setup's operations: {[o.get('name') for o in ops]}")
    check(not ops[0].get("error"), f"the chamfer is refused: {ops[0].get('error')}")
    frame = answer["work"]
    cuts = [m["to"] for m in ops[0]["toolpath"]["moves"] if m.get("kind") != "rapid"]
    check(cuts, "the chamfer has no cutting moves")
    # The tip's heights where it cuts along the chain (below the retract).
    tips = [model_point(frame, p) for p in cuts]
    tips = [p for p in tips if p[2] < HIGH]
    low = min(p[2] for p in tips)
    high = max(p[2] for p in tips)
    check(abs(low - (LOW - DEPTH)) < 0.05, f"the lowest tip is at Z{low:.4f}, not Z{LOW - DEPTH:.4f}")
    check(abs(high - (HIGH - DEPTH)) < 0.05,
          f"the highest tip is at Z{high:.4f}, not about Z{HIGH - DEPTH:.4f}")
    print(f"ok   the chamfer along the chain: its tip from Z{low:.3f} up to Z{high:.3f}, "
          f"{len(cuts)} cutting moves")

    # The simulation: the part cut only where the chamfer is. The cutting
    # moves as plan segments (each from the move before it): a straight
    # piece of the chain is one long move, so the distance is to the
    # segments, not to their ends.
    segments = []
    before = None
    for m in ops[0]["toolpath"]["moves"]:
        if m.get("kind") != "rapid":
            segments.append((before or m["to"], m["to"]))
        before = m["to"]
    _, answer = run(options.cli, work, "simulate", design, steps,
                    query={"query": "cam_simulate", "setup": SETUP, "result": "remaining",
                           "resolution": RESOLUTION})
    remaining = answer.get("remaining")
    check(isinstance(remaining, dict), f"the simulation gives no remaining material: {list(answer)}")
    reach = OFFSET + WIDTH + 3.0 * RESOLUTION
    for gouge in remaining.get("gouges", []):
        at = gouge["at"]
        near = min(plan_distance(at, a, b) for a, b in segments)
        check(near <= reach, f"the part is cut {gouge['thickness']:.3f} mm into {near:.3f} mm "
                             f"from the chamfer's path (more than {reach:.3f})")
    deepest = float(remaining.get("gouge", 0.0))
    check(deepest <= WIDTH / math.tan(HALF) + 2.0 * RESOLUTION,
          f"the part is cut {deepest:.3f} mm deep, deeper than the chamfer")
    print(f"ok   the simulation cuts the part only at the chamfer: {len(remaining.get('gouges', []))} "
          f"places, at most {deepest:.3f} mm deep")
    return 0


if __name__ == "__main__":
    sys.exit(main())
