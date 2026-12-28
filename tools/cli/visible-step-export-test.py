# SPDX-License-Identifier: MIT
"""STEP files of the visible bodies, written and read back on the real kernel
(mitcad#7494): what File > Export's Visible bodies sends for STEP AP214 and
STEP AP242.

A car of boxes: Shell and Track in the root, Canopy in a component placed
away from the origin, and Wheel placed twice in Chassis.

1. Track hidden by its own light bulb and Chassis by its occurrence's, so
   that both wheels are hidden with their parent: the file holds Shell and
   Canopy alone, where the design has them, and names nothing else.
2. Chassis shown again and its second wheel isolated: the file holds that
   wheel alone, at that placement, not the first one, nor the chassis.

Each file is read into a new design as plain bodies, whose list is every
body of the file, a hidden one too.

  python3 visible-step-export-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(45)
NEAR = 1e-4
SCHEMAS = {"ap214": "AUTOMOTIVE_DESIGN", "ap242": "AP242"}


def box(corner, length, width, height):
    return {"cmd": "add_feature", "def": {
        "type": "box", "plane": "xy", "corner": corner, "length": length, "width": width,
        "height": height, "operation": "new_body"}}


def component(name, at):
    return {"cmd": "create_component", "name": name, "transform": {"translation": at}}


CAR = [
    box([0, 0], 80, 40, 20),
    {"cmd": "rename_body", "uid": "F1.b0", "name": "Shell"},
    box([0, 100], 200, 10, 2),
    {"cmd": "rename_body", "uid": "F2.b0", "name": "Track"},
    component("Canopy", [20, 10, 20]),
    box([0, 0], 30, 20, 10),
    {"cmd": "rename_body", "uid": "F3.b0", "name": "Canopy"},
    {"cmd": "activate_component", "component": "C0"},
    component("Chassis", [0, 0, -10]),
    box([0, 0], 80, 40, 5),
    {"cmd": "rename_body", "uid": "F4.b0", "name": "Chassis"},
    component("Wheel", [0, -10, 0]),
    box([0, 0], 10, 5, 10),
    {"cmd": "rename_body", "uid": "F5.b0", "name": "Wheel"},
    {"cmd": "activate_component", "component": "Chassis"},
    {"cmd": "copy_occurrence", "occurrence": "Chassis:1/Wheel:1", "transform": {"translation": [60, -10, 0]}},
    {"cmd": "activate_component", "component": "C0"},
]
SHOW_CAR = [
    {"cmd": "set_body_visible", "uid": "F2.b0", "visible": False},
    {"cmd": "set_occurrence_visible", "occurrence": "Chassis:1", "visible": False},
]
SHOW_WHEEL = [
    {"cmd": "set_occurrence_visible", "occurrence": "Chassis:1", "visible": True},
    {"cmd": "set_isolation", "items": [{"occurrence": "O2/O4"}]},
]
# Each case's bodies, where the design has them: the volume, the box.
EXPECTED = {
    "car": [(6000, [20, 10, 20], [50, 30, 30]), (64000, [0, 0, 0], [80, 40, 20])],
    "wheel": [(500, [60, -10, -10], [70, -5, 0])],
}


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def run(cli, folder, name, steps):
    """The steps' answers."""
    with open(os.path.join(folder, f"{name}.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    result = subprocess.run([cli, "run", f"{name}.json", "--answers", f"{name}-answers.json"], cwd=folder,
                            capture_output=True, text=True, encoding="utf-8", timeout=TIMEOUT, check=False)
    check(result.returncode == 0, f"{name} ({result.returncode}):\n{result.stdout}{result.stderr}")
    with open(os.path.join(folder, f"{name}-answers.json"), encoding="utf-8") as f:
        return [json.loads(a) if isinstance(a, str) else a for a in json.load(f)]


def near(a, b):
    return all(abs(x - y) <= NEAR for x, y in zip(a, b))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = os.path.abspath(options.cli)
    folder = os.path.abspath(options.work)
    os.makedirs(folder, exist_ok=True)

    files = [(case, schema, f"{case}-{schema}.step") for case in EXPECTED for schema in SCHEMAS]

    def exports(wanted):
        return [{"cmd": "export", "path": name, "format": "step", "schema": schema, "visible": True}
                for case, schema, name in files if case == wanted]

    run(cli, folder, "write", CAR + SHOW_CAR + exports("car") + SHOW_WHEEL + exports("wheel"))

    # Every file into one new design, each as bodies of its own feature.
    answers = run(cli, folder, "read", [
        {"cmd": "import_file", "path": name, "structure": "base", "wrap": False} for _, _, name in files
    ] + [{"query": {"query": "bodies", "properties": True}}])
    bodies = {body["uid"]: body for body in answers[-1]}
    read = 0
    for (case, schema, name), answer in zip(files, answers):
        found = sorted((bodies[b["uid"]] for b in answer["bodies"]), key=lambda b: b["volume"])
        read += len(found)
        told = [(b["name"], b["volume"], b["bbox"]) for b in found]
        check(len(found) == len(EXPECTED[case]), f"{name} holds {told}")
        for body, (volume, low, high) in zip(found, EXPECTED[case]):
            check(abs(body["volume"] - volume) <= NEAR * volume and near(body["bbox"]["min"], low)
                  and near(body["bbox"]["max"], high), f"{name}: {told}, expected {EXPECTED[case]}")
        with open(os.path.join(folder, name), encoding="utf-8") as f:
            text = f.read()
        header, data = text.split("DATA;", 1)
        check(SCHEMAS[schema] in header, f"{name} is not a STEP {schema.upper()} file: {header}")
        for hidden in ("Track",) + (("Chassis", "Wheel") if case == "car" else ("Shell", "Canopy", "Wheel:1")):
            check(f"'{hidden}'" not in data, f"{name} names {hidden}, which the design does not show")
        print(f"ok   {name}: {told}")
    check(read == len(bodies), f"the files hold {len(bodies)} bodies, {read} of them told by the imports")
    print("PASS")


if __name__ == "__main__":
    main()
