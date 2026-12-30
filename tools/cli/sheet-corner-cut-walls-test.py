# SPDX-License-Identifier: MIT
"""The thickness edges of a Corner Round's and a Corner Chamfer's corners at
walls an Extrude cut left in a sheet (mitcad#7835), built by the real kernel:
what an edit of the two lists and highlights once the timeline is rolled back
to the feature (`sheet_corner_edges`).

The sheet is a 60 x 40 x 2 Face (F3, sketch F2, x 0..60, y 0..40) with a notch
(F5, sketch F4) an Extrude cuts in from its side y = 0: x 20..40, y 0..10. No
sheet feature comes between the cut and the corners, so the notch's walls carry
the cut's names (F5:side(c...)). The corners, taken as the view picks them:

- (20, 10), between two walls of the notch;
- (40, 0), between a wall of the notch and the Face's own side;
- (0, 0), between two sides of the Face;
- (40, 10), between two walls of the notch.

A Corner Round (F6) takes the first three and a Corner Chamfer (F7) the last.
With the marker before the round, each stored corner is on the edge it was
picked by.

  python3 sheet-corner-cut-walls-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(60)
BODY = "F3.b0"
NEAR = 1e-6  # mm
REGION = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
# Each corner's place, and how many of its edge's two faces the cut named.
CORNERS = [((20.0, 10.0), 2), ((40.0, 0.0), 1), ((0.0, 0.0), 0), ((40.0, 10.0), 2)]

SHEET = [
    {"cmd": "add_feature", "def": {
        "type": "sheet_rules", "thickness": 2, "bend_radius": 3,
        "allowance": {"type": "k_factor", "k": 0.3}, "reference_side": "front",
        "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
        "corner_relief": {"type": "round", "width": 2, "depth": 3}}},
    {"cmd": "sketch.create"},
    {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 60, "height": 40},
    {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
                                   "profiles": [{"sketch": "F2", "region": REGION}]}},
    {"cmd": "sketch.create"},
    {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [20, -10], "width": 20,
     "height": 20},
    {"cmd": "add_feature", "def": {
        "type": "extrude", "profiles": [{"sketch": "F4", "region": REGION}],
        "extent": {"type": "symmetric", "distance": 20}, "operation": "cut",
        "participants": [BODY], "sheet_walls": "square"}},
    {"expect": {"feature": "F5", "status": "ok", "bodies": 1}},
    {"expect": {"body": BODY, "volume": 4400}},
    {"expect": {"query": {"query": "sheet_state", "body": BODY}, "result": {"status": "valid"}}},
]


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def run(options, name, steps, queries, opened=None):
    """mitcad-cli run of `steps` (on the design `opened`), saved as `name`:
    the file and the answers of `queries` asked after them."""
    def path(what):
        return os.path.join(options.work, f"{name}{what}")

    def written(what, content):
        with open(path(what), "w", encoding="utf-8") as f:
            json.dump(content, f, indent=1)
        return path(what)

    arguments = [options.cli, "run", written(".json", steps), "--save", path(".mitcad")]
    if opened:
        arguments += ["--open", opened]
    for i, query in enumerate(queries):
        arguments += ["--query", written(f"-query{i}.json", query), path(f"-answer{i}.json")]
    done = subprocess.run(arguments, capture_output=True, text=True, encoding="utf-8",
                          errors="replace", timeout=TIMEOUT, check=False)
    check(done.returncode == 0, f"{name} ({done.returncode}):\n{done.stdout}{done.stderr}")
    answers = []
    for i in range(len(queries)):
        with open(path(f"-answer{i}.json"), encoding="utf-8") as f:
            answers.append(json.load(f))
    return path(".mitcad"), answers


def edge_at(edges, place, cut_walls):
    """The name of the edge through the thickness at `place`."""
    names = [e["name"] for e in edges if e.get("name") and e.get("start") and e.get("end")
             and math.dist(e["start"][:2], place) <= NEAR and math.dist(e["end"][:2], place) <= NEAR]
    check(len(names) == 1, f"the edges through the thickness at {place} are {names}")
    check(names[0].count("F5:side(") == cut_walls,
          f"the edge at {place} is {names[0]}, not on {cut_walls} walls the cut named, "
          "so this test shows nothing")
    return names[0]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    options.cli = os.path.abspath(options.cli)
    options.work = os.path.abspath(options.work)
    os.makedirs(options.work, exist_ok=True)

    sheet, (edges,) = run(options, "sheet", SHEET,
                          [{"query": "edges", "body": BODY, "geometry": True}])
    names = [edge_at(edges, place, cut_walls) for place, cut_walls in CORNERS]
    _, picked = run(options, "picked", [], [
        {"query": "sheet_reference", "body": BODY, "edge": name} for name in names], sheet)
    corners = [answer.get("corner") for answer in picked]
    check(all(corners), f"the edges {names} name the corners {corners}")

    _, (found,) = run(options, "rolled-back", [
        {"cmd": "add_feature", "def": {"type": "sheet_corner_round", "body": BODY,
                                       "corners": corners[:3], "radius": 2}},
        {"expect": {"feature": "F6", "status": "ok", "bodies": 1}},
        {"cmd": "add_feature", "def": {"type": "sheet_corner_chamfer", "body": BODY,
                                       "corners": corners[3:],
                                       "distances": {"first": 2, "second": 2}}},
        {"expect": {"feature": "F7", "status": "ok", "bodies": 1}},
        {"cmd": "set_marker", "position": 5},
    ], [{"query": "sheet_corner_edges", "body": BODY, "corners": corners}], sheet)
    check(found == {"body": BODY, "edges": names},
          f"before the round the corners are on {found}, picked on {names}")
    print(f"ok   each corner is on the edge it was picked by: {names}")


if __name__ == "__main__":
    main()
