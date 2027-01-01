# SPDX-License-Identifier: MIT
"""Split Body of two surface bodies as GitHub mitcad/Mitcad#2146 reports it
(mitcad#8127), with the real kernel: two open half cylinders (radius 10,
20 high) and one plane across both, Extend Splitting Tool on, Offset 0 mm.
It failed with "a body: the splitting tool does not divide the body".

- Keep Selected before the tool: the panel's first preview of the tool keeps
  every piece, to list them. Four, two of each body, each dot on its piece.
- The lower piece of one body and the upper one of the other kept, by the
  entries the dots give: these two alone, one face each, open at the cut; one
  Undo gives the bodies back.
- Saved, opened again and the plane moved by 1 mm: the same two pieces, and a
  feature on a face of one of them still finds it.
- All Pieces: four surface bodies, whose areas add up to the bodies'.
- A plane that crosses one body only fails and leaves both as they are.

  python3 split-surface-bodies-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import shutil
import subprocess
import sys

import test_time_scale

RADIUS, HEIGHT = 10.0, 20.0
NEAR = 1e-5  # mm


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def wall(height):
    return math.pi * RADIUS * height


def feature(**definition):
    return {"cmd": "add_feature", "def": definition}


def half_cylinder(sketch, x):
    """An open surface body: the arc of y > 0 about (x, 0), extruded."""
    return [
        {"cmd": "sketch.create", "plane": "xy"},
        {"cmd": "sketch.arc", "sketch": sketch, "mode": "center", "center": [x, 0], "start": [x + RADIUS, 0],
         "end": [x - RADIUS, 0]},
        feature(type="extrude", surface=True, curves={"sketch": sketch, "curves": ["c1"]},
                extent={"type": "distance", "distance": HEIGHT}, operation="new_body"),
    ]


def split(tool="F5", **more):
    return feature(type="split_body", bodies=["F2.b0", "F4.b0"], tool=tool, offset=0, extend=True, **more)


def sheet(body, low, high):
    """What a wall from `low` to `high` is: one face with no cap."""
    return {"expect": {"body": body, "faces": 1, "edges": 4, "volume": 0, "area": wall(high - low)}}


WHOLE = [{"expect": {"bodies": 2}}, sheet("F2.b0", 0, HEIGHT), sheet("F4.b0", 0, HEIGHT)]
DESIGN = [
    {"cmd": "add_parameter", "name": "cut", "expression": "8 mm"},
    *half_cylinder("F1", 0.0),
    *half_cylinder("F3", 40.0),
    feature(type="construction_plane", definition={"type": "offset", "plane": "xy", "distance": "cut"}),
    *WHOLE,
]


class Runner:
    def __init__(self, cli, work):
        self.cli, self.work = os.path.abspath(cli), work

    def write(self, name, value):
        with open(os.path.join(self.work, name), "w", encoding="utf-8") as f:
            json.dump(value, f, indent=1)
        return name

    def run(self, name, steps, opened=None, ask=None):
        """Runs the steps and saves <name>.mitcad; the answer of `ask`, a
        command to preview or a query, after them."""
        arguments = [self.cli, "run", self.write(f"{name}.json", steps), "--save", f"{name}.mitcad"]
        if opened:
            arguments += ["--open", f"{opened}.mitcad"]
        if ask:
            arguments += ["--preview" if "cmd" in ask else "--query", self.write(f"{name}-ask.json", ask),
                          f"{name}-answer.json"]
        done = subprocess.run(arguments, cwd=self.work, capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=test_time_scale.limit(60), check=False)
        check(done.returncode == 0, f"{name} ({done.returncode}):\n{done.stdout}{done.stderr}")
        if not ask:
            return None
        with open(os.path.join(self.work, f"{name}-answer.json"), encoding="utf-8") as f:
            return json.load(f)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    runner = Runner(options.cli, work)

    preview = runner.run("design", DESIGN, ask=split())
    check(preview.get("status") == "ok", f"the first preview: {preview}")
    dots = preview.get("piece_choices", [])
    check([dot["body"] for dot in dots] == ["F2.b0", "F2.b0", "F4.b0", "F4.b0"], f"the pieces listed: {dots}")
    for dot, x, low, high in zip(dots, (0, 0, 40, 40), (0, 8, 0, 8), (8, 20, 8, 20)):
        at = dot["point"]
        check(abs(math.hypot(at[0] - x, at[1]) - RADIUS) < NEAR and at[1] > 0 and low < at[2] < high,
              f"a dot is not on its piece (z {low} to {high}): {dot}")
    print("ok   four pieces listed, each dot on its piece")

    picked = split(keep=[dots[0]["keep"], dots[3]["keep"]])
    kept = [{"expect": {"bodies": 2}}, sheet("F2.b0", 0, 8), sheet("F4.b0", 8, HEIGHT)]
    runner.run("undone", [picked, *kept, {"cmd": "undo"}, *WHOLE], opened="design")
    faces = runner.run("kept", [picked, *kept], opened="design", ask={"query": "faces", "body": "F4.b0"})
    print("ok   the two pieces picked are kept, one Undo brings the bodies back")

    face = faces[0]["names"][0]
    runner.run("after", [feature(type="reference_faces", sources=[{"body": "F4.b0", "faces": [face]}]),
                         sheet("F7.b0", 8, HEIGHT)], opened="kept")
    runner.run("moved", [{"cmd": "set_parameter", "name": "cut", "value": 9},
                         {"expect": {"feature": "F6", "status": "ok"}}, {"expect": {"feature": "F7", "status": "ok"}},
                         {"expect": {"bodies": 3}}, sheet("F2.b0", 0, 9), sheet("F4.b0", 9, HEIGHT),
                         sheet("F7.b0", 9, HEIGHT)], opened="after")
    print("ok   opened again with the plane moved: the same pieces, the later feature on its face")

    runner.run("all", [split(), {"expect": {"feature": "F6", "status": "ok"}}, {"expect": {"bodies": 4}},
                       sheet("F2.b0", 0, 8), sheet("F6.b0", 8, HEIGHT), sheet("F4.b0", 0, 8),
                       sheet("F6.b1", 8, HEIGHT)], opened="design")
    print("ok   All Pieces: four surface bodies")

    runner.run("missed", [split(tool="yz"),
                          {"expect": {"feature": "F6", "status": "error",
                                      "error_contains": "the splitting tool does not divide the body"}},
                          *WHOLE], opened="design")
    print("ok   a plane across one body only fails and changes neither")
    return 0


if __name__ == "__main__":
    sys.exit(main())
