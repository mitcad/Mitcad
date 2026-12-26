# SPDX-License-Identifier: MIT
"""A curved element nearly folded flat at its corner does not set a study's
largest stress (mitcad#6764, GitHub mitcad/Mitcad#1945).

The reporter's plate, 80 x 40 x 5 mm with a countersunk hole of 4.5 mm (9 mm,
90 degrees) at (40, 0), held at one end and loaded with 1 N down at the
other, made and saved with `mitcad-cli run` and solved with `mitcad-cli
simulate` as reported: study Coarse on elements of 15 / 6 mm, which gave
42.4 MPa at one node of the hole's bottom edge, Fine on 2 mm (0.54 MPa, a
safety factor of 445), and Middle on 12 / 4 mm (24.8 MPa before).

Checked on the two coarse meshes: the largest stress and the lowest safety
factor within 20 % of the 2 mm mesh's, no edge of the hole's bottom rim over
more than 60 degrees of it (Middle's smallest size, 4 mm, left one over 111
degrees, and a safety factor 23 % high), no node's stress far above every
node's it shares an element with, the smallest Jacobian ratio of the curved
elements at least the mesher's tenth, and no warning of a nearly flat
element; on every mesh the largest displacement within the reported ones and
the reaction the load's.

  python3 simulation-flat-corner-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import re
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(100)
SCRIPT = [
    {"cmd": "add_feature", "def": {
        "type": "box", "plane": "xy", "corner": [0, -20], "length": 80, "width": 40, "height": 5,
        "operation": "new_body"}},
    {"cmd": "add_feature", "def": {
        "type": "hole",
        "placement": {"type": "face", "body": "F1.b0", "face": "F1:top", "points": [[40, 0, 5]]},
        "diameter": 4.5, "kind": {"type": "countersink", "diameter": 9, "angle": "90 deg"},
        "extent": {"type": "through_all"}}},
    {"cmd": "create_material", "id": "al", "name": "Al", "density": 2.7,
     "properties": {"youngs_modulus": 70000, "poissons_ratio": 0.33, "yield_strength": 240}},
    {"cmd": "set_body_material", "uid": "F1.b0", "material": "al"},
    {"cmd": "add_simulation_study", "name": "Coarse", "kind": "static", "bodies": ["F1.b0"],
     "supports": [{"name": "Fixed", "faces": ["F1:side3"], "type": "fixed"}],
     "loads": [{"name": "Tip", "faces": ["F1:side1"], "type": "force", "force": [0, 0, -1]}],
     "mesh": {"max_size": 15, "min_size": 6}},
    {"cmd": "copy_simulation_study", "name": "Coarse", "new_name": "Fine"},
    {"cmd": "edit_simulation_study", "name": "Fine", "mesh": {"max_size": 2}},
    {"cmd": "copy_simulation_study", "name": "Coarse", "new_name": "Middle"},
    {"cmd": "edit_simulation_study", "name": "Middle", "mesh": {"max_size": 12, "min_size": 4}},
]
# How far the coarse meshes' numbers may be from the fine one's.
NEAR = 0.2
# The material's yield strength, MPa.
YIELD = 240.0
# The largest displacements reported, mm, on the 15 / 6 mm and the 2 mm mesh,
# and how near the 2 mm mesh's stays. The coarse meshes have smaller elements
# round the hole than the reported one, so theirs lie between the two.
DISPLACEMENT = (0.00561, 0.00571)
DISPLACEMENT_NEAR = 0.01
# The most of the hole's rim an edge spans, degrees: elements of 30 degrees,
# split above 56.
RIM_SPAN = 60.0
HOLE = (40.0, 0.0, 2.25)
# The most a stressed node may lie above the highest node next to it (the
# false one was about 80 times higher).
ABOVE_NEIGHBOURS = 2.0
# The mesher's bar for a curved element's Jacobian.
NEARLY_FLAT = 0.1

failures = []


def check(what, passed):
    print(f"{'ok' if passed else 'FAILED'}: {what}")
    if not passed:
        failures.append(what)


def call(arguments):
    done = subprocess.run(arguments, capture_output=True, text=True, encoding="utf-8", timeout=TIMEOUT)
    if done.returncode != 0:
        sys.exit(f"{' '.join(arguments[1:3])} failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    return done.stdout


def data(vtk, name):
    """The numbers of one data array of a .vtu file."""
    found = re.search(rf'<DataArray [^>]*Name="{name}"[^>]*>([^<]*)</DataArray>', vtk)
    if not found:
        sys.exit(f"the VTK file has no {name}")
    return [float(value) for value in found.group(1).split()]


def alone(vtk):
    """The most a node of at least half the largest stress lies above the
    highest one it shares an element with."""
    stress = data(vtk, "von_mises")
    nodes = [int(value) for value in data(vtk, "connectivity")]
    highest = [0.0] * len(stress)
    for first in range(0, len(nodes), 10):
        element = nodes[first:first + 10]
        for node in element:
            highest[node] = max([highest[node]] + [stress[other] for other in element if other != node])
    peak = max(stress)
    return max(value / beside if beside > 0.0 else math.inf
               for value, beside in zip(stress, highest) if value >= 0.5 * peak)


def rim_span(vtk):
    """The most of the hole's bottom rim an element's edge spans, degrees: the
    widest gap between neighbouring corner nodes on it."""
    flat = data(vtk, "points")
    points = [flat[i:i + 3] for i in range(0, len(flat), 3)]
    nodes = [int(value) for value in data(vtk, "connectivity")]
    x, y, radius = HOLE
    angle = {n: math.atan2(p[1] - y, p[0] - x) for n, p in enumerate(points)
             if abs(p[2]) < 1e-6 and abs(math.hypot(p[0] - x, p[1] - y) - radius) < 1e-4}
    corners = {node for first in range(0, len(nodes), 10) for node in nodes[first:first + 4] if node in angle}
    if not corners:
        sys.exit("the mesh has no nodes on the hole's bottom rim")
    around = sorted(angle[node] for node in corners)
    return math.degrees(max(b - a for a, b in zip(around, around[1:] + [around[0] + math.tau])))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    script = os.path.join(args.work, "plate.json")
    design = os.path.join(args.work, "plate.mitcad")
    with open(script, "w", encoding="utf-8") as file:
        json.dump(SCRIPT, file)
    call([args.cli, "run", script, "--save", design])

    peaks = {}
    for study in ("Fine", "Coarse", "Middle"):
        vtk = os.path.join(args.work, f"{study}.vtu")
        answer = json.loads(call([args.cli, "simulate", design, study, "--vtk", vtk]))
        case, mesh = answer["cases"][0], answer["mesh"]
        stress, factor = case["max_von_mises"], case["min_safety_factor"]
        moved = case["max_displacement"]["value"]
        body = mesh["bodies"][0]
        ratio = body["quality"]["min_jacobian_ratio"]
        print(f"{study}: {mesh['elements']} elements, {moved:.5f} mm, {stress['value']:.4f} MPa at {stress['at']}, "
              f"safety factor {factor['value']:.1f}, smallest Jacobian ratio {ratio:.4f}, "
              f"{body['straightened']} edges straightened, warnings {mesh['warnings']}")
        peaks[study] = (stress["value"], factor["value"])
        low, high = (DISPLACEMENT[1], DISPLACEMENT[1]) if study == "Fine" else DISPLACEMENT
        check(f"{study}: the largest displacement {moved:.5f} mm is within the reported {low} to {high} mm",
              (1 - DISPLACEMENT_NEAR) * low <= moved <= (1 + DISPLACEMENT_NEAR) * high)
        check(f"{study}: the safety factor is the yield strength over the largest stress",
              abs(factor["value"] * stress["value"] - YIELD) < 1e-6 * YIELD)
        reaction = case["reactions"][0]["force"]
        check(f"{study}: the support carries the load, {reaction}",
              all(abs(a - b) < 1e-4 for a, b in zip(reaction, (0.0, 0.0, 1.0))))
        check(f"{study}: no curved element is nearly flat, {ratio:.4f}", NEARLY_FLAT <= ratio <= 1.0)
        check(f"{study}: no warning of a nearly flat element",
              "flat_at_peak" not in mesh and not any("nearly flat" in text for text in mesh["warnings"]))
        if study == "Fine":
            continue
        for what, value, wanted in zip(("largest stress", "safety factor"), peaks[study], peaks["Fine"]):
            check(f"{study}: the {what} {value:.4g} is within 20 % of the 2 mm mesh's {wanted:.4g}",
                  abs(value - wanted) <= NEAR * wanted)
        with open(vtk, encoding="utf-8") as file:
            text = file.read()
        above, span = alone(text), rim_span(text)
        check(f"{study}: no edge spans more of the hole's rim than {span:.1f} degrees", span <= RIM_SPAN)
        check(f"{study}: no node stands out, the most {above:.2f} times the highest next to it",
              above <= ABOVE_NEIGHBOURS)

    if failures:
        sys.exit(f"simulation flat corner reported: {len(failures)} failed")
    print("simulation flat corner reported: ok")


if __name__ == "__main__":
    main()
