# SPDX-License-Identifier: MIT
"""A plate's nozzles assigned by hand (mitcad#6676), exported fresh and sliced
by Bambu Studio's command line, the 3MF not edited.

A diagnosis script run by hand where the slicer is installed, not a ctest: no
check machine has the slicer. What the export writes is checked in every
check without it (nozzle_assignments_6676_tests in core.model.print and cli.mcp).
The slicer must have been started once on the account, so that its data folder
holds its printer presets.

The project is one the slicer saved: a printer of two nozzles, five
filaments, the project's own mode Auto For Flush and one plate whose filaments
are assigned to nozzles by hand (reported: all five to nozzle 1). Its settings
are imported into a new design, each filament's material goes on a solid of
its own, the design is saved and opened again, exported and sliced. Then:

- the export's plate has the project's plate's mode and, per filament, its
  nozzle and volume type, and the project's own mode is unchanged;
- the slicer exits with 0 and writes the plate's G-code;
- `Metadata/slice_info.config` lists every filament on the nozzle it is
  assigned to. `group_id` is the slicer's own number of a nozzle, from 0
  (several, with commas, for a filament printed with several), and each
  `<nozzle>` record there names the extruder its number belongs to: every
  number of a filament must belong to the assigned one. With every filament
  assigned to nozzle 1 (reported) each `group_id` must be 0 as well. Without
  such records the number is taken as the assigned nozzle less one, as it is
  on a printer with one nozzle per extruder.

The slicer's version is printed first, then a line per filament. The slicer's
output is kept in the work folder (slicer-output.txt), and its own words for a
failure (`error_string` of its result.json) are in the failure's message.

The slicer: MITCAD_BAMBU_STUDIO (its executable), else on Windows
`C:\\Program Files\\Bambu Studio\\bambu-studio.exe`. Skipped without it.

  python3 plate-nozzles-slice-test.py --cli <mitcad-cli> --project <project.3mf> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys
import time
import xml.etree.ElementTree as ElementTree
import zipfile

import test_time_scale

SKIP = "plate nozzles slice: skipped"
CLI_TIMEOUT = test_time_scale.limit(300)
SLICE_TIMEOUT = test_time_scale.limit(1800)
WINDOWS_SLICER = r"C:\Program Files\Bambu Studio\bambu-studio.exe"
MODE = "filament_map_mode"
# The solids: 10 mm cubes, 20 mm apart.
SIZE = 10
STEP = 20


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def find_slicer():
    """Bambu Studio's executable, or None."""
    given = os.environ.get("MITCAD_BAMBU_STUDIO", "")
    if given:
        if os.path.isfile(given):
            return given
        print(f"{SKIP} (MITCAD_BAMBU_STUDIO is no file)")
        return None
    if os.name == "nt" and os.path.isfile(WINDOWS_SLICER):
        return WINDOWS_SLICER
    print(f"{SKIP} (no Bambu Studio: set MITCAD_BAMBU_STUDIO)")
    return None


def start(command, timeout, what):
    """A command's exit code and output."""
    try:
        done = subprocess.run(command, capture_output=True, timeout=timeout, check=False)
    except subprocess.TimeoutExpired:
        sys.exit(f"FAIL: {what} timed out")
    return done.returncode, (done.stdout.decode(errors="replace")
                             + done.stderr.decode(errors="replace"))


def run(command, timeout, what):
    code, out = start(command, timeout, what)
    check(code == 0, f"{what} exited with {code}: {out[-3000:]}")


def slice_project(slicer, exported, work):
    """The path of the export as the slicer wrote it, sliced."""
    folder = os.path.join(work, "sliced")
    os.makedirs(folder, exist_ok=True)
    began = time.time()
    code, out = start([slicer, "--slice", "0", "--outputdir", folder,
                       "--export-3mf", "sliced.3mf", exported], SLICE_TIMEOUT, "the slicing")
    with open(os.path.join(work, "slicer-output.txt"), "w", encoding="utf-8") as f:
        f.write(out)

    def written(name):
        """The file, unless an earlier run left it there (file times may be
        as coarse as 2 s)."""
        path = os.path.join(folder, name)
        return path if os.path.isfile(path) and os.path.getmtime(path) >= began - 2 else None

    said, result = "", written("result.json")
    if result:
        with open(result, encoding="utf-8") as f:
            said = json.load(f).get("error_string", "")
    check(code == 0, f"the slicing exited with {code} ({said}): {out[-3000:]}")
    sliced = written("sliced.3mf")
    check(sliced, "the slicer wrote no sliced 3MF")
    return sliced


def check_sliced(info, want):
    """The slicer's record of its plate (slice_info.config) against `want`,
    the (nozzle, volume type) of each filament by its colour."""
    versions = [item.get("value") for item in info.iter("header_item")
                if item.get("key") == "X-BBL-Client-Version"]
    print(f"sliced by version {versions[0] if versions else 'unknown'}")
    extruders = {n.get("id"): int(n.get("extruder_id")) for n in info.findall("plate/nozzle")}
    # Every line before the first check, so that a failure shows them all.
    filaments = []
    for filament in info.findall("plate/filament"):
        slot, color = filament.get("id"), filament.get("color", "").lower()[:7]
        groups = [g.strip() for g in filament.get("group_id", "").split(",") if g.strip()]
        nozzle = want[color][0] if color in want else None
        filaments.append((slot, color, groups, nozzle))
        print(f"filament {slot}: assigned to nozzle {nozzle}, group_id {','.join(groups)}")
    for group, extruder in extruders.items():
        print(f"group_id {group} is on nozzle {extruder}")
    check(len(filaments) == len(want), f"{len(filaments)} filaments sliced, not {len(want)}")
    all_first = all(nozzle == 1 for nozzle, _ in want.values())
    for slot, color, groups, nozzle in filaments:
        check(nozzle is not None, f"filament {slot} has the colour {color}, not of the project")
        check(groups, f"filament {slot} has no group_id")
        for group in groups:
            used = extruders.get(group) if extruders else int(group) + 1
            check(used == nozzle,
                  f"filament {slot} is in group {group} on nozzle {used}, assigned to {nozzle}")
        check(not all_first or groups == ["0"],
              f"filament {slot} is in group {','.join(groups)}, not in 0 as reported")


def read_project(path):
    """A project's settings, and each plate's own keys."""
    with zipfile.ZipFile(path) as package:
        settings = json.loads(package.read("Metadata/project_settings.config"))
        root = ElementTree.fromstring(package.read("Metadata/model_settings.config"))
    plates = [{m.get("key"): m.get("value") for m in plate.findall("metadata")}
              for plate in root.findall("plate")]
    return settings, plates


def by_color(settings, keys):
    """(nozzle, volume type) of each filament by its colour."""
    colors = [c.lower()[:7] for c in settings["filament_colour"]]
    nozzles = [int(n) for n in keys["filament_maps"].split()]
    volumes = [int(n) for n in keys.get("filament_volume_maps", "").split()]
    volumes += [0] * (len(nozzles) - len(volumes))
    check(len(nozzles) == len(colors), f"{len(nozzles)} nozzles of {len(colors)} filaments")
    return dict(zip(colors, zip(nozzles, volumes)))


def script(work, name, steps):
    path = os.path.join(work, name)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    return path


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--project", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    slicer = find_slicer()
    if slicer is None:
        return
    os.makedirs(args.work, exist_ok=True)
    project, plates = read_project(args.project)
    by_hand = [plate for plate in plates if plate.get(MODE) == "Manual"]
    check(len(by_hand) == 1, f"{len(by_hand)} plates of the project are assigned by hand, not 1")
    want = by_color(project, by_hand[0])
    count = len(project["filament_colour"])
    check(len(want) == count, "the project's filaments need a colour each")

    # The project's settings in a design, saved; its materials' ids.
    design = os.path.join(args.work, "nozzles.mitcad")
    run([args.cli, "run", script(args.work, "import.json", [
        {"cmd": "import_print_profile", "path": os.path.abspath(args.project)}]),
         "--save", design, "--force"], CLI_TIMEOUT, "the import")
    with open(design, encoding="utf-8") as f:
        assigned = json.load(f)["nozzle_assignments"][0]["filaments"]
    check(len(assigned) == count, f"{len(assigned)} materials assigned, not {count}")
    # A solid of each; saved and opened again for the export.
    steps = []
    for index, assignment in enumerate(assigned):
        steps += [
            {"cmd": "add_feature", "def": {
                "type": "box", "plane": "xy", "corner": [index * STEP, 0], "length": SIZE,
                "width": SIZE, "height": SIZE, "operation": "new_body"}},
            {"cmd": "set_body_material", "uid": f"F{index + 1}.b0", "material": assignment["material"]}]
    run([args.cli, "run", script(args.work, "solids.json", steps), "--open", design,
         "--save", design, "--force"], CLI_TIMEOUT, "the solids")
    exported = os.path.join(os.path.abspath(args.work), "export.3mf")
    run([args.cli, "run", script(args.work, "export.json", [
        {"cmd": "export", "path": exported, "dialect": "bambu_studio"}]), "--open", design],
        CLI_TIMEOUT, "the export")
    settings, plates = read_project(exported)
    check(len(plates) == 1, f"the export has {len(plates)} plates, not 1")
    check(plates[0].get(MODE) == "Manual", f"the export's plate: {plates[0].get(MODE)}")
    check(by_color(settings, plates[0]) == want,
          f"the export's nozzles {by_color(settings, plates[0])}, the project's {want}")
    check(settings.get(MODE) == project.get(MODE),
          f"the project's own mode is {settings.get(MODE)}, was {project.get(MODE)}")

    with zipfile.ZipFile(slice_project(slicer, exported, os.path.abspath(args.work))) as package:
        check("Metadata/plate_1.gcode" in package.namelist(), "the plate has no G-code")
        info = ElementTree.fromstring(package.read("Metadata/slice_info.config"))
    check_sliced(info, want)
    print("ok   every filament is sliced on the nozzle it is assigned to")


if __name__ == "__main__":
    main()
