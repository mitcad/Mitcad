#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Checks the 3MF that Send to Slicer wrote of the design of
tools/ui-scripts/plate-nozzles.mitcad-ui (mitcad#6676): two plates, each with
its own nozzles assigned by hand (the first the imported ones, the second
the ones chosen in Plate Settings), and the objects they name.

Usage: plate-nozzles-verify.py <file.3mf>
"""
import sys
import xml.etree.ElementTree as ElementTree
import zipfile

# Each plate's nozzles and volume types, by filament slot.
WANT = [("1 2", "0 1"), ("1 1", "0 1")]


def fail(message):
    print(f"FAIL: {message}", file=sys.stderr)
    sys.exit(1)


def main():
    if len(sys.argv) != 2:
        fail("usage: plate-nozzles-verify.py <file.3mf>")
    with zipfile.ZipFile(sys.argv[1]) as package:
        settings = ElementTree.fromstring(package.read("Metadata/model_settings.config"))
        model = ElementTree.fromstring(package.read("3D/3dmodel.model"))
    built = {i.get("objectid") for i in model.iter() if i.tag.rsplit("}", 1)[-1] == "item"}
    plates = settings.findall("plate")
    if len(plates) != len(WANT):
        fail(f"{len(plates)} plates, not {len(WANT)}")
    named = set()
    for number, (plate, want) in enumerate(zip(plates, WANT), 1):
        keys = {m.get("key"): m.get("value") for m in plate.findall("metadata")}
        if keys.get("filament_map_mode") != "Manual":
            fail(f"plate {number}: its mode is {keys.get('filament_map_mode')}, not Manual")
        got = (keys.get("filament_maps"), keys.get("filament_volume_maps"))
        if got != want:
            fail(f"plate {number}: nozzles and volume types {got}, not {want}")
        here = {m.get("value") for i in plate.findall("model_instance")
                for m in i.findall("metadata") if m.get("key") == "object_id"}
        if len(here) != 1 or not here <= built:
            fail(f"plate {number}: its objects {sorted(here)} are not one of the build's {sorted(built)}")
        named |= here
    if named != built:
        fail(f"the plates name {sorted(named)}, the file builds {sorted(built)}")
    print("ok   two plates, each with its own nozzles and its object")


if __name__ == "__main__":
    main()
