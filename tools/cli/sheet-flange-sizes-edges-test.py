# SPDX-License-Identifier: MIT
"""A Flange on two edges lists its Angle and Length for the view, built
by the real kernel (mitcad#4727, after mitcad#3717; MitCad Cloud report
#1877). Everything is made by `mitcad-cli run` in the work folder.

The design is the UI test's sheet (tools/ui-scripts/sheet-flange-sizes-edges.json,
whose flange's first edge is y = 0 instead): sheet rules F1 (t = 3, r = 1), a 100 x 60 rectangle at x = 0..100,
y = 0..60, the sheet Face F3 on it and SheetFlange1 F4 as the reported
flange: Inside, -90 degrees, Inner Length 22, on the edges x = 100 (first)
and y = 60, which meet at a corner. The bend starts (R + T) tan(A / 2) in
from each edge: 4 mm at -90 degrees, 2.3094 mm at -60; the wall's inner
surface is T = 3 mm in from it at -90 degrees.

The preview of F4's edit (as the Flange panel makes it) lists in
`flange_sizes`:

- `angle` and `length`, no offsets or relief (their fields are hidden for
  several edges);
- on the first edge: the ring's axis along it (y), its centre on the
  bend's start line x = 96 within the edge, the Length from the wall's
  inner surface x = 97, square to the panel and the edge; drawn as for the
  same flange on its first edge alone;
- Angle turns the panel's flat continuation about the edge onto the
  wall's direction (Length's);
- Length 30: the Length measured from the same line the same way, the ring
  where it was; Angle -60: the ring on the bend's new start line x =
  97.6906, turning onto the wall's new direction;
- on two edges that do not meet, x = 100 (first) and x = 0, with the
  Length the parameter WallLength (22 mm): every bend end is free, so the
  bend runs along the whole edge and the ring is at its middle, y = 30;
  the Length and the ring as for the flange on its first edge alone.

  python3 sheet-flange-sizes-edges-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(300)
AT = 1e-3  # mm, as the UI test reads the positions
DIRECTION = 1e-6

FIRST = "c2[c1,c3]"  # x = 100
SECOND = "c3[c2,c4]"  # y = 60
OPPOSITE = "c4[c3,c1]"  # x = 0


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def write(path, value):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(value, f, indent=1)


def read(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def dot(a, b):
    return sum(a[i] * b[i] for i in range(3))


def text(p):
    return "(" + ", ".join(f"{v:.6f}" for v in p) + ")"


def turned(v, axis, angle):
    """`v` turned by `angle` about the unit `axis` (right-handed)."""
    c, s = math.cos(angle), math.sin(angle)
    k = axis
    cross = [k[1] * v[2] - k[2] * v[1], k[2] * v[0] - k[0] * v[2], k[0] * v[1] - k[1] * v[0]]
    along = dot(k, v)
    return [v[i] * c + cross[i] * s + k[i] * along * (1.0 - c) for i in range(3)]


def off_line(p, origin, direction):
    """How far `p` is from the line through `origin` along the unit
    `direction`."""
    d = [p[i] - origin[i] for i in range(3)]
    t = dot(d, direction)
    return math.sqrt(max(0.0, dot(d, d) - t * t))


def edge(segment):
    return {"panel": {"feature": "F3", "slot": 0},
            "curve": {"type": "sketch", "sketch": "F2", "segment": segment}}


def flange(angle=-math.pi / 2.0, length=22.0, edges=(FIRST, SECOND)):
    d = {"type": "sheet_flange", "body": "F3.b0", "boundary": edge(edges[0]),
         "angle": angle, "length": {"mode": "inner", "value": length}, "position": "inside"}
    if len(edges) > 1:
        d["boundaries"] = [edge(s) for s in edges[1:]]
    return d


DESIGN = [
    {"cmd": "add_feature", "def": {
        "type": "sheet_rules", "thickness": 3, "bend_radius": 1,
        "allowance": {"type": "k_factor", "k": 0.44}, "reference_side": "front",
        "bend_relief": {"type": "round", "width": 2, "depth": 3},
        "corner_relief": {"type": "round", "width": 2, "depth": 3}}},
    {"cmd": "sketch.create"},
    {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 100, "height": 60},
    {"cmd": "add_feature", "def": {
        "type": "sheet_face", "rules": "F1",
        "profiles": [{"sketch": "F2", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}},
    {"expect": {"feature": "F3", "status": "ok", "body": "F3.b0"}},
    {"cmd": "add_feature", "def": flange()},
    {"expect": {"feature": "F4", "status": "ok", "body": "F3.b0"}},
]


def sizes(cli, work, case, definition, before=()):
    """The flange's sizes in the preview of F4's edit with `definition`,
    after the steps `before` on the design."""
    script = os.path.join(work, f"{case}-script.json")
    asked = os.path.join(work, f"{case}-preview.json")
    answer = os.path.join(work, f"{case}-preview-answer.json")
    write(script, [{"comment": f"mitcad#4727: {case}."}] + DESIGN + list(before))
    write(asked, {"cmd": "edit_feature", "uid": "F4", "def": definition})
    done = subprocess.run([cli, "run", script, "--preview", asked, answer], cwd=work,
                          capture_output=True, text=True, encoding="utf-8", errors="replace",
                          timeout=TIMEOUT, check=False)
    check(done.returncode == 0,
          f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    preview = read(answer)
    check(preview.get("status") == "ok",
          f"{case}: the preview is {preview.get('status')}: {preview.get('error')}")
    found = preview.get("flange_sizes")
    check(isinstance(found, dict), f"{case}: the preview reports no flange sizes")
    for size in ("angle", "length"):
        check(isinstance(found.get(size), dict),
              f"{case}: the {size} is missing: {sorted(found)}")
    return found


def on_first_edge(case, ring, x):
    check(abs(abs(ring["axis"][1]) - 1.0) <= DIRECTION,
          f"{case}: the Angle's axis {text(ring['axis'])} is not along the first edge (y)")
    o = ring["origin"]
    check(abs(o[0] - x) <= AT and 0.0 < o[1] < 56.0,
          f"{case}: the Angle's ring at {text(o)}, not on x = {x:.6f} within the first edge")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = os.path.abspath(options.cli)
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)

    found = sizes(cli, work, "two-edges", flange())
    extra = [s for s in ("start", "end", "relief_width", "relief_depth") if s in found]
    check(not extra, f"two-edges: sizes of a flange on one edge listed: {extra}")
    ring, length = found["angle"], found["length"]
    on_first_edge("two-edges", ring, 96.0)
    o = length["origin"]
    check(abs(o[0] - 97.0) <= AT and 0.0 < o[1] < 56.0,
          f"two-edges: the Length starts at {text(o)}, not on the wall's inner surface x = 97")
    d = length["direction"]
    check(abs(d[0]) <= DIRECTION and abs(d[1]) <= DIRECTION,
          f"two-edges: the Length runs {text(d)}, not square to the panel and the edge")
    wall = turned(ring["reference"], ring["axis"], -math.pi / 2.0)
    check(math.dist(wall, d) <= DIRECTION,
          f"two-edges: Angle turns {text(ring['reference'])} onto {text(wall)}, not onto the "
          f"wall's direction {text(d)}")
    print("ok   two edges: Angle and Length on the first edge, no offsets or relief")

    one = sizes(cli, work, "first-edge", flange(edges=(FIRST,)))
    axis = one["angle"]["axis"]
    check(abs(abs(dot(ring["axis"], axis)) - 1.0) <= DIRECTION,
          f"Angle's axis {text(ring['axis'])} is not along the first edge's {text(axis)}")
    check(off_line(ring["origin"], one["angle"]["origin"], axis) <= AT,
          f"Angle's ring at {text(ring['origin'])} is off the first edge's bend axis through "
          f"{text(one['angle']['origin'])}")
    check(math.dist(d, one["length"]["direction"]) <= DIRECTION,
          f"Length runs {text(d)}, not as on the first edge {text(one['length']['direction'])}")
    check(off_line(o, one["length"]["origin"], axis) <= AT,
          f"Length starts at {text(o)}, off the first edge's line through "
          f"{text(one['length']['origin'])}")
    print("ok   two edges: drawn as for the flange on its first edge alone")

    longer = sizes(cli, work, "length-30", flange(length=30.0))
    again = longer["length"]
    check(math.dist(again["direction"], d) <= DIRECTION,
          f"length-30: the Length runs {text(again['direction'])}, not {text(d)}")
    check(off_line(again["origin"], o, ring["axis"]) <= AT,
          f"length-30: the Length starts at {text(again['origin'])}, off the line through "
          f"{text(o)}")
    on_first_edge("length-30", longer["angle"], 96.0)
    print("ok   Length 30: measured from the same line the same way, the Angle where it was")

    angle = -math.pi / 3.0
    steeper = sizes(cli, work, "angle-60", flange(angle=angle))
    ring = steeper["angle"]
    on_first_edge("angle-60", ring, 100.0 - 4.0 * math.tan(math.pi / 6.0))
    wall = turned(ring["reference"], ring["axis"], angle)
    check(math.dist(wall, steeper["length"]["direction"]) <= DIRECTION,
          f"angle-60: Angle turns {text(ring['reference'])} onto {text(wall)}, not onto the "
          f"wall's direction {text(steeper['length']['direction'])}")
    print("ok   Angle -60: the ring on the bend's new start line, turning onto the wall")

    apart = sizes(cli, work, "edges-apart", flange(length="WallLength", edges=(FIRST, OPPOSITE)),
                  before=[{"cmd": "add_parameter", "name": "WallLength", "expression": "22", "unit": "mm"}])
    extra = [s for s in ("start", "end", "relief_width", "relief_depth") if s in apart]
    check(not extra, f"edges-apart: sizes of a flange on one edge listed: {extra}")
    on_first_edge("edges-apart", apart["angle"], 96.0)
    middle = apart["angle"]["origin"]
    check(abs(middle[1] - 30.0) <= AT,
          f"edges-apart: the Angle's ring at {text(middle)}, not at the edge's middle y = 30")
    check(off_line(middle, one["angle"]["origin"], axis) <= AT,
          f"edges-apart: the Angle's ring at {text(middle)} is off the first edge's bend axis "
          f"through {text(one['angle']['origin'])}")
    check(math.dist(apart["length"]["direction"], one["length"]["direction"]) <= DIRECTION,
          f"edges-apart: the Length runs {text(apart['length']['direction'])}, not as on the first "
          f"edge {text(one['length']['direction'])}")
    check(off_line(apart["length"]["origin"], one["length"]["origin"], axis) <= AT,
          f"edges-apart: the Length starts at {text(apart['length']['origin'])}, off the first "
          f"edge's line through {text(one['length']['origin'])}")
    print("ok   two edges that do not meet, Length by a parameter: drawn as on the first edge alone")
    return 0


if __name__ == "__main__":
    sys.exit(main())
