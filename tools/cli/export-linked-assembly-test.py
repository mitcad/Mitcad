# SPDX-License-Identifier: MIT
"""The 3MF and STL files of a linked assembly, read back (mitcad#7906,
cloud report #2722): slicers failed on those of a large one.

The designs are made here, a small one of the report's shape. `stud.mitcad`
is a plate and a round pin; `wall.mitcad` a board and the linked stud at
three places, one turned; `house.mitcad` the linked wall at three places,
one turned and one hidden. The report's three exports, as File › Export
sends them with nothing selected (3MF with High and Low refinement, a
binary STL with High), are read by mesh_export_files.py, which checks each
file's own references, numbers and length. Then:

  - 3MF: a mesh for each of the three bodies, placed 14 times, at the
    fourteen boxes worked out here from the designs' sizes and turns, no
    more and no less; the hidden wall is not among them;
  - STL: the facets of the 3MF file with High at every placement, with its
    box and its volume;
  - the volumes are the designs'.

  python3 export-linked-assembly-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import itertools
import json
import math
import os
import subprocess

import test_time_scale
from mesh_export_files import Box, Stl, ThreeMf, check

TIMEOUT = test_time_scale.limit(60)

PIN = 12.0  # the pin's diameter, mm
# The bodies' boxes in their own designs, (low, high).
PLATE = ((0, 0, 0), (60, 20, 5))
ROUND = ((94, 4, 0), (106, 16, 30))
BOARD = ((0, -40, 0), (460, -30, 100))


def body(definition):
    return {"cmd": "add_feature",
            "def": dict(definition, plane="xy", symmetric=False, operation="new_body", participants=[])}


def block(low, high):
    return body({"type": "box", "corner": [low[0], low[1]], "length": high[0] - low[0],
                 "width": high[1] - low[1], "height": high[2] - low[2]})


STUD = [block(*PLATE),
        body({"type": "cylinder", "center": [100, 10], "diameter": PIN, "height": 30})]
WALL = [block(*BOARD),
        {"cmd": "insert_component", "path": "stud.mitcad", "name": "Stud"},
        {"cmd": "copy_occurrence", "occurrence": "Stud:1", "transform": {"translation": [200, 0, 0]}},
        {"cmd": "copy_occurrence", "occurrence": "Stud:1",
         "transform": {"translation": [400, 0, 0], "rotation": {"axis": [0, 0, 1], "angle": "90 deg"}}}]
HOUSE = [{"cmd": "insert_component", "path": "wall.mitcad", "name": "Wall"},
         {"cmd": "copy_occurrence", "occurrence": "Wall:1",
          "transform": {"translation": [0, 3000, 0], "rotation": {"axis": [1, 0, 0], "angle": "90 deg"}}},
         {"cmd": "copy_occurrence", "occurrence": "Wall:1", "transform": {"translation": [0, 0, 7000]}},
         {"cmd": "set_occurrence_visible", "occurrence": "Wall:3", "visible": False}]
# The same placements as they move a point.
STUDS = [lambda x, y, z: (x, y, z), lambda x, y, z: (x + 200, y, z), lambda x, y, z: (400 - y, x, z)]
WALLS = [lambda x, y, z: (x, y, z), lambda x, y, z: (x, 3000 - z, y)]

EXPORTS = [("high.3mf", {"format": "3mf", "refinement": "high"}),
           ("low.3mf", {"format": "3mf", "refinement": "low"}),
           ("high.stl", {"format": "stl", "refinement": "high"})]
# What a round pin's mesh lacks to the pin: mm at a chord of Low's 30
# degrees (High's 8 degrees are finer), and of the pins' volume.
SHORT = PIN / 2 * (1 - math.cos(math.radians(15))) + 0.01
LACK = {"high.3mf": 0.01, "low.3mf": 0.06, "high.stl": 0.01}
PIN_VOLUME = math.pi * PIN * PIN / 4 * 30


def expected_boxes():
    """The box of each body at each place the house shows it at."""
    boxes = []
    for wall in WALLS:
        for (low, high), places in ((BOARD, STUDS[:1]), (PLATE, STUDS), (ROUND, STUDS)):
            for stud in places:
                box = Box()
                box.add([wall(*stud(*corner)) for corner in itertools.product(*zip(low, high))])
                boxes.append(box)
    return boxes


def volume():
    def size(low, high):
        return math.prod(b - a for a, b in zip(low, high))
    return len(WALLS) * (size(*BOARD) + len(STUDS) * (size(*PLATE) + PIN_VOLUME))


def check_volume(name, found):
    """Only the round pins may lack a little of their volume."""
    pins = len(WALLS) * len(STUDS) * PIN_VOLUME
    lack = (volume() - found) / pins
    check(-1e-3 < lack < LACK[name], f"{name}: {found:.1f} mm3 of {volume():.1f}")


def run(cli, folder, name, steps, arguments):
    with open(os.path.join(folder, name), "w", encoding="utf-8") as f:
        json.dump(steps, f)
    result = subprocess.run([cli, "run", name] + arguments, cwd=folder, capture_output=True, text=True,
                            encoding="utf-8", errors="replace", timeout=TIMEOUT, check=False)
    check(result.returncode == 0, f"{name} ({result.returncode}):\n{result.stdout}{result.stderr}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    cli, folder = os.path.abspath(args.cli), os.path.abspath(args.work)
    os.makedirs(folder, exist_ok=True)

    steps = []
    for name, options in EXPORTS:
        path = os.path.join(folder, name)
        # An older run's file does not pass for this one's.
        with open(path, "wb"):
            pass
        steps.append(dict({"cmd": "export", "path": path, "visible": True}, **options))
    run(cli, folder, "stud.json", STUD, ["--save", "stud.mitcad", "--force"])
    run(cli, folder, "wall.json", WALL, ["--save", "wall.mitcad", "--force"])
    run(cli, folder, "house.json", HOUSE, ["--save", "house.mitcad", "--force"])
    run(cli, folder, "export.json", steps, ["--open", "house.mitcad"])

    expected = expected_boxes()
    whole = Box()
    for box in expected:
        whole.join(box)
    facets, boxes = {}, {}
    for name in ("high.3mf", "low.3mf"):
        model = ThreeMf(os.path.join(folder, name))
        placed = model.placed()
        places = sorted(len(at) for _, at in placed)
        check(places == [2, 6, 6], f"{name}: the meshes are placed {places} times, not [2, 6, 6]")
        left = list(expected)
        boxes[name] = Box()
        for part, at in placed:
            check(part.collapsed == 0, f"{name}: {part.name}: {part.collapsed} collapsed triangles")
            for transform in at:
                box = part.box(transform)
                boxes[name].join(box)
                match = next((b for b in left if box.past(b) < 0.01 and b.past(box) < SHORT), None)
                check(match is not None, f"{name}: {part.name} is shown nowhere at {box}")
                left.remove(match)
        check(not left, f"{name}: nothing at {', '.join(map(str, left))}")
        facets[name] = sum(part.triangles * len(at) for part, at in placed)
        check_volume(name, sum(part.volume * len(at) for part, at in placed))
        print(f"ok   {name}: {len(placed)} meshes at {len(expected)} places, {facets[name]} facets, "
              f"{boxes[name]}")
    check(facets["low.3mf"] < facets["high.3mf"], "Low is as fine as High")

    stl = Stl(os.path.join(folder, "high.stl"))
    check(stl.facets == facets["high.3mf"],
          f"high.stl: {stl.facets} facets, {facets['high.3mf']} in the placed meshes of high.3mf")
    check(stl.collapsed == 0, f"high.stl: {stl.collapsed} collapsed facets")
    check(stl.box.far(boxes["high.3mf"]) < 0.01, f"high.stl: {stl.box}, not {boxes['high.3mf']}")
    check(stl.box.past(whole) < 0.01, f"high.stl: {stl.box} reaches out of the design's {whole}")
    check_volume("high.stl", stl.volume)
    print(f"ok   high.stl: {stl.facets} facets in {stl.size} bytes, {stl.box}")


if __name__ == "__main__":
    main()
