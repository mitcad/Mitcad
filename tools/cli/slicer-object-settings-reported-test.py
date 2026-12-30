# SPDX-License-Identifier: MIT
"""The object settings of a slicer's 3MF project on the case of GitHub
mitcad/Mitcad#2046 (mitcad#7492; never committed), run as reported.

The report's archive is in `github-2046/` under MITCAD_MITCAD_REPORTED,
found by its content id: a script of two boxes on one print plate and six
made-up slicer presets it imports. Only Body1 has values of its own:
supports, an outer brim, an outer wall acceleration and six walls. The
script writes out.3mf for OrcaSlicer, whose Metadata/model_settings.config
had the first three on Body1's `<part>`, where that slicer drops them.

They stand on Body1's `<object>` now, once each, and the walls on its part;
Body2 has the process's four walls on its part and nothing on its object.

Skipped when the folder or the archive is not there.

  python3 slicer-object-settings-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import io
import os
import subprocess
import sys
import xml.etree.ElementTree as ElementTree
import zipfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import test_time_scale  # noqa: E402
from reported_designs import check, check_ended, content_id  # noqa: E402

FOLDER = "github-2046"
ARCHIVE = "445d794d"
SKIP = "slicer object settings reported: skipped"
TIMEOUT = test_time_scale.limit(60)


def find_archive():
    folder = os.path.join(os.environ.get("MITCAD_MITCAD_REPORTED", ""), FOLDER)
    if os.path.isdir(folder):
        for name in sorted(os.listdir(folder)):
            path = os.path.join(folder, name)
            if os.path.isfile(path):
                with open(path, "rb") as f:
                    data = f.read()
                if content_id(data) == ARCHIVE:
                    return data
    print(f"{SKIP} (no archive {ARCHIVE} in MITCAD_MITCAD_REPORTED/{FOLDER})")
    return None


def values(element):
    """An element's own values, without its name and filament slot."""
    found = [(m.get("key"), m.get("value")) for m in element.findall("metadata")]
    return sorted(v for v in found if v[0] not in ("name", "extruder"))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    archive = find_archive()
    if archive is None:
        return
    folder = os.path.abspath(os.path.join(args.work, "reported"))
    with zipfile.ZipFile(io.BytesIO(archive)) as package:
        package.extractall(folder)
    done = subprocess.run([os.path.abspath(args.cli), "run", "steps.json"], cwd=folder,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=TIMEOUT,
                          check=False)
    check_ended("the reported script", done.returncode, done.stdout.decode(errors="replace"))
    with zipfile.ZipFile(os.path.join(folder, "out.3mf")) as package:
        root = ElementTree.fromstring(package.read("Metadata/model_settings.config"))
    written = {}
    for item in root.findall("object"):
        name = next(m.get("value") for m in item.findall("metadata") if m.get("key") == "name")
        written[name] = (values(item), [values(part) for part in item.findall("part")])
    check(written == {
        "Body1": ([("brim_type", "outer_only"), ("enable_support", "1"),
                   ("outer_wall_acceleration", "3000")], [[("wall_loops", "6")]]),
        "Body2": ([], [[("wall_loops", "4")]]),
    }, f"the objects' values and their parts': {written}")
    print("ok   supports, brim and acceleration on Body1's object, the walls on the parts")


if __name__ == "__main__":
    main()
