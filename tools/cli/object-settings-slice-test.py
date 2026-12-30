# SPDX-License-Identifier: MIT
"""Objects' own supports, brim and accelerations (mitcad#7492), exported
fresh and sliced by OrcaSlicer's command line, the 3MF not edited.

A diagnosis script run by hand where the slicer is installed, not a ctest:
no check machine has the slicer. What the export writes is checked in every
check without it (print_object_settings_7492_tests in core.model.print and
cli.slicer_object_settings_reported). Written for OrcaSlicer 2.5.5.

Eight T-shaped bodies, whose arms overhang, on three plates (3, 3 and 2):
Body1 alone prints with supports, Body4 alone with a brim, and Body8 alone
with a process whose outer walls accelerate at 5000 mm/s², the others' at
3000. Then, in the plates' G-code:

- supports are printed in Body1 alone, a brim on Body4's plate alone;
- above the first layers, the outer walls of the seven bodies are printed at
  3000 mm/s² and Body8's at 5000.

  python3 object-settings-slice-test.py --cli <mitcad-cli> --slicer <OrcaSlicer> --work <folder>
"""

import argparse
import importlib
import os
import re
import sys
import zipfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
# The runs of the slicer and of mitcad-cli, as the plate nozzles' script
# has them.
slicing = importlib.import_module("plate-nozzles-slice-test")

PLATES = (("One", (1, 2, 3)), ("Two", (4, 5, 6)), ("Three", (7, 8)))
BODIES = 8
FIRST_LAYERS = 0.5  # mm: the first layer has an acceleration of its own
OBJECT = re.compile(r"^; printing object (Body\d+)\b")
ACCELERATION = re.compile(r"^(?:M204 .*?[SP]|SET_VELOCITY_LIMIT .*?ACCEL=)(\d+)")


def design(exported):
    """The steps that make the bodies, their settings and plates."""
    process = {"layer_height": 0.2, "support_material": False, "brim_type": "no_brim"}
    steps = [
        {"cmd": "create_print_profile", "kind": "printer", "name": "Bench", "values": {
            "bed_shape": [[0, 0], [256, 0], [256, 256], [0, 256]], "max_print_height": 250,
            "nozzle_diameter": 0.4}, "slicer": {"orcaslicer": {"gcode_flavor": "klipper"}}},
        {"cmd": "create_print_profile", "kind": "process", "name": "Calm",
         "values": dict(process, external_perimeter_acceleration=3000)},
        {"cmd": "create_print_profile", "kind": "process", "name": "Fast",
         "values": dict(process, external_perimeter_acceleration=5000)},
        {"cmd": "set_property", "owner": "C0", "set": "Print Printer", "key": "profile",
         "value": "bench"},
        {"cmd": "set_property", "owner": "C0", "set": "Print Process", "key": "profile",
         "value": "calm"}]
    owners = []
    for index in range(BODIES):
        left = index * 50
        steps += [
            {"cmd": "add_feature", "def": {
                "type": "box", "plane": "xz", "corner": [left + 10, 0], "length": 10,
                "width": 15, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {
                "type": "box", "plane": "xz", "corner": [left, 15], "length": 30,
                "width": 5, "height": 10, "operation": "join"}}]
        owners.append(f"F{2 * index + 1}.b0")

    def body_value(number, key, value):
        steps.append({"cmd": "set_property", "owner": owners[number - 1],
                      "set": "Print Process", "key": key, "value": value})

    body_value(1, "support_material", True)
    body_value(4, "brim_type", "outer_only")
    body_value(4, "brim_width", 5)
    body_value(8, "profile", "fast")
    for name, numbers in PLATES:
        steps += [{"cmd": "add_print_plate", "name": name},
                  {"cmd": "place_on_plate", "plate": name,
                   "items": [{"body": owners[n - 1]} for n in numbers]}]
    steps.append({"cmd": "export", "path": exported, "format": "3mf",
                  "dialect": "orcaslicer", "plates": "one_file"})
    return steps


def printed(gcode):
    """What a plate's G-code prints: the bodies with supports, whether it
    has a brim, and each body's accelerations of its outer walls above the
    first layers."""
    supports, brim, walls = set(), False, {}
    body, kind, acceleration = None, "", None
    height = 0.0
    for line in gcode.splitlines():
        found = OBJECT.match(line)
        accelerates = ACCELERATION.match(line)
        if found:
            body = found.group(1)
        elif line.startswith("; stop printing object"):
            body = None
        elif line.startswith(";TYPE:"):
            kind = line[len(";TYPE:"):].strip()
            brim = brim or kind == "Brim"
        elif line.startswith(";Z:"):
            height = float(line[len(";Z:"):])
        elif accelerates:
            acceleration = int(accelerates.group(1))
        elif line.startswith("G1 ") and " E" in line and body:
            if kind.startswith("Support"):
                supports.add(body)
            elif kind == "Outer wall" and height > FIRST_LAYERS:
                walls.setdefault(body, set()).add(acceleration)
    return supports, brim, walls


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--slicer", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    exported = os.path.join(work, "export.3mf")
    slicing.run([args.cli, "run", slicing.script(work, "design.json", design(exported))],
                slicing.CLI_TIMEOUT, "the export")
    with zipfile.ZipFile(slicing.slice_project(args.slicer, exported, work)) as package:
        plates = [printed(package.read(f"Metadata/plate_{i + 1}.gcode").decode("utf-8"))
                  for i in range(len(PLATES))]
    for (name, _), found in zip(PLATES, plates):
        print(f"plate {name}: supports, brim, outer walls' accelerations: {found}")
    for (name, numbers), (supports, brim, walls) in zip(PLATES, plates):
        slicing.check(supports == ({"Body1"} if 1 in numbers else set()),
                      f"supports on plate {name}: {supports}")
        slicing.check(brim == (4 in numbers), f"a brim on plate {name}: {brim}")
        want = {f"Body{n}": {5000 if n == 8 else 3000} for n in numbers}
        slicing.check(walls == want, f"plate {name}'s outer walls: {walls}, not {want}")
    print("ok   supports, brim and accelerations as each body has them")


if __name__ == "__main__":
    main()
