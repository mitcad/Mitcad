# SPDX-License-Identifier: MIT
"""The two-extruder print project of a reported four-plate design
(mitcad#5785), with the real kernel.

The design (saved with MitCad 0.93.0): four plates of seven bodies in two
colours of one PETG material, for a printer of two extruders whose
presets keep values per nozzle variant (two extruders, seven nozzle
variants), imported from the slicer's installed presets. Its export to
Bambu Studio named no bed surface, so the slicer took the cool plate, on
which the material does not print (a bed temperature of 0) and refused to
slice; it had no `filament_self_index`; and the process's values per
nozzle variant had one entry where the process names seven variants.

The design is in `h2d-3mf-project-settings-0930/` (or `ticket-5785/`)
under MITCAD_MITCAD_REPORTED (the test files' `mitcad-reported/`), found by
its content id (the first 8 hex digits of its SHA-256), copied into the
work folder. A fresh export of its plates to Bambu Studio
(`"plates": "one_file"`) is checked:

- `curr_bed_type` is a surface every filament prints on: the design sets
  none, and the material has a temperature above 0 on the textured plate
  first, so `Textured PEI Plate`; its plate temperatures there above 0.
- `filament_self_index` numbers the two filaments, and every list across
  filaments (`filament_colour`, `filament_extruder_variant`,
  `nozzle_temperature`) has an entry per filament.
- The process's lists per nozzle variant (the speeds and accelerations)
  have an entry per entry of `print_extruder_id`, as
  `print_extruder_variant` has, more than one.
- The bed surface is no preset's setting: no `different_settings_to_system`
  entry names it.
- The four plates keep their objects (one, one, one and four), the seven
  build items are those objects; the fourth plate's objects print with
  one filament, the other plates' with the other.

Whether the slicer then slices the four plates is a check in the slicer
itself, not here: h2d-project-slice-reported-test.py, a diagnosis script
run by hand where the slicer is installed.

Skipped when the folder or the design is not there.

  python3 h2d-project-settings-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import xml.etree.ElementTree as ElementTree
import zipfile

import test_time_scale

DESIGN = "cd3c9703"  # the saved design with the updated profiles
FOLDERS = ["h2d-3mf-project-settings-0930", "ticket-5785"]
SKIP = "h2d project settings reported: skipped"
TIMEOUT = test_time_scale.limit(900)

# The process's lists per nozzle variant the reported export wrote with
# one entry.
PROCESS_VARIANT_LISTS = [
    "outer_wall_speed",
    "inner_wall_speed",
    "sparse_infill_speed",
    "top_surface_speed",
    "travel_speed",
    "default_acceleration",
    "outer_wall_acceleration",
    "initial_layer_speed",
]
# The plates' numbers of objects, in order.
PLATE_OBJECTS = [1, 1, 1, 4]


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design():
    """The design's bytes, or None."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    if not reported:
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED is not set)")
        return None
    for folder in FOLDERS:
        path = os.path.join(reported, folder)
        if not os.path.isdir(path):
            continue
        for name in sorted(os.listdir(path)):
            file = os.path.join(path, name)
            if not (name.lower().endswith(".mitcad") and os.path.isfile(file)):
                continue
            with open(file, "rb") as f:
                data = f.read()
            if content_id(data) == DESIGN:
                return data
    print(f"{SKIP} (no design {DESIGN} in {', '.join(FOLDERS)})")
    return None


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def run_cli(cli, arguments, what):
    try:
        run = subprocess.run([cli] + arguments, capture_output=True, timeout=TIMEOUT, check=False)
    except subprocess.TimeoutExpired:
        sys.exit(f"FAIL: {what} timed out")
    out = run.stdout.decode(errors="replace") + run.stderr.decode(errors="replace")
    check(run.returncode == 0, f"{what} failed ({run.returncode}): {out[-3000:]}")
    return out


def local_name(element):
    return element.tag.rsplit("}", 1)[-1]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    data = find_design()
    if data is None:
        return
    os.makedirs(args.work, exist_ok=True)
    design = os.path.join(args.work, "design.mitcad")
    with open(design, "wb") as f:
        f.write(data)
    out = os.path.join(args.work, "plates.3mf")
    script = os.path.join(args.work, "export.json")
    steps = [{"cmd": "export", "path": out, "format": "3mf", "plates": "one_file",
              "dialect": "bambu_studio"}]
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    run_cli(args.cli, ["run", script, "--open", design], "the export of the plates")
    check(os.path.isfile(out), "the export wrote no 3MF")
    with zipfile.ZipFile(out) as package:
        settings = json.loads(package.read("Metadata/project_settings.config"))
        model_settings = package.read("Metadata/model_settings.config")
        model = package.read("3D/3dmodel.model")

    # The bed surface: one every filament prints on.
    check(settings.get("printer_model") == "Bambu Lab H2D",
          f"the printer model: {settings.get('printer_model')}")
    check(settings.get("curr_bed_type") == "Textured PEI Plate",
          f"the bed surface: {settings.get('curr_bed_type')}")
    for key in ["textured_plate_temp", "textured_plate_temp_initial_layer"]:
        values = settings.get(key, [])
        check(len(values) == 2 and all(float(v) > 0 for v in values),
              f"{key} on the written surface: {values}")

    # The filaments and their entries.
    check(settings.get("filament_self_index") == ["1", "2"],
          f"filament_self_index: {settings.get('filament_self_index')}")
    for key in ["filament_colour", "filament_extruder_variant", "nozzle_temperature",
                "filament_settings_id"]:
        check(len(settings.get(key, [])) == 2, f"{key}: {settings.get(key)}")

    # The process's values per nozzle variant.
    variants = settings.get("print_extruder_id", [])
    check(len(variants) > 1, f"print_extruder_id: {variants}")
    check(len(settings.get("print_extruder_variant", [])) == len(variants),
          f"print_extruder_variant: {settings.get('print_extruder_variant')}")
    for key in PROCESS_VARIANT_LISTS:
        values = settings.get(key)
        check(isinstance(values, list) and len(values) == len(variants),
              f"{key}: {values} for {len(variants)} nozzle variants")

    # No preset lists the bed surface as its own.
    for entry in settings.get("different_settings_to_system", []):
        check("curr_bed_type" not in entry.split(";"),
              "different_settings_to_system names curr_bed_type")

    # The plates, their objects and the objects' filaments.
    root = ElementTree.fromstring(model_settings)
    extruders = {}
    for obj in root.findall("object"):
        for meta in obj.findall("metadata"):
            if meta.get("key") == "extruder":
                extruders[obj.get("id")] = meta.get("value")
    plates = []
    for plate in root.findall("plate"):
        ids = []
        for instance in plate.findall("model_instance"):
            for meta in instance.findall("metadata"):
                if meta.get("key") == "object_id":
                    ids.append(meta.get("value"))
        plates.append(ids)
    check([len(p) for p in plates] == PLATE_OBJECTS, f"objects per plate: {plates}")
    last = {extruders.get(i) for i in plates[3]}
    others = {extruders.get(i) for p in plates[:3] for i in p}
    check(len(last) == 1 and len(others) == 1 and last != others,
          f"the plates' filaments: {others} and {last}")
    items = [e for e in ElementTree.fromstring(model).iter() if local_name(e) == "item"]
    check(len(items) == 7, f"{len(items)} build items")
    check({item.get("objectid") for item in items} == set(extruders),
          "the build items are not the plates' objects")
    print("h2d project settings reported: ok")


if __name__ == "__main__":
    main()
