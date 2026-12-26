#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Chooses the components of tools/ui-placed-packages-looks-test.sh.

ui-placed-packages-plan.py <packages folder> <work folder>

The packages (one component library per folder) are not in the repository,
nor are they named here: the components are found by what they are, so that
the test runs with any packages that have such ones. Of one library a
socket (a sleeve along z with a hole mount frame at each end) and a nipple
that goes into it (a shaft mount frame at each end, of the same diameter),
which have no appearance in common; of another library a screw (one shaft
mount frame). Each has the option Material, whose next value after the
default one gives another appearance.

Copies of the two libraries with only these components go to
<work>/first and <work>/second. Prints the `set` lines of the input script
tools/ui-scripts/placed-packages.mitcad-ui.
"""

import json
import math
import shutil
import sys
from pathlib import Path


class Component:
    def __init__(self, folder, entry):
        self.folder = folder
        self.entry = entry
        self.design = json.loads((folder / entry["path"]).read_text(encoding="utf-8"))
        self.values = {p["name"]: p.get("value") for p in self.design["parameters"]}

    def number(self, value):
        """A stored value: a number, or a parameter's as the design has it."""
        return self.values.get(value) if isinstance(value, str) else value

    def looks(self):
        return {look["id"] for look in self.design.get("appearances", [])}

    def other_look(self):
        """The appearance of the Material after the default one; None
        without one."""
        material = next((p for p in self.design["parameters"] if p["name"] == "Material"), None)
        table = self.design.get("configurations") or {}
        shown = {body.get("appearance") for body in self.design["bodies"]}
        others = self.looks() - shown
        rows = {row["name"]: row["values"] for row in table.get("rows", [])}
        start = rows.get(table.get("default"))
        if material is None or start is None or len(shown) != 1 or len(others) != 1:
            return None
        values = material.get("values", [])
        if start.get("Material") not in values[:-1]:
            return None
        following = values[values.index(start["Material"]) + 1]
        if dict(start, Material=following) not in rows.values():
            return None
        return others.pop()

    def frames(self, kind):
        """{z of the frame's direction: its place along z} and its
        diameter, of the frames on the z axis; empty when the component has
        others."""
        places, diameters = {}, set()
        for feature in self.design["features"]:
            mount = feature.get("mount")
            if feature["type"] != "joint_origin" or not mount:
                continue
            geometry = feature["geometry"]
            if mount["kind"] != kind or not isinstance(geometry, dict) or "normal" not in geometry:
                return {}, None
            normal, origin = geometry["normal"], geometry["origin"]
            if normal[:2] != [0, 0] or origin[:2] != [0, 0]:
                return {}, None
            offset = self.number(feature.get("offset", 0))
            places[normal[2]] = origin[2] + normal[2] * (offset or 0)
            diameters.add(self.number(mount["diameter"]))
        return places, diameters.pop() if len(diameters) == 1 else None

    def sleeve(self):
        """(outer radius, radius of the bore at the upper end, height) of a
        cylinder on the xy plane bored from both ends; None for others."""
        first, *rest = self.design["features"]
        if first["type"] != "cylinder" or first.get("plane") != "xy" or first["operation"] != "new_body":
            return None
        planes = {f["uid"] for f in rest if f["type"] == "construction_plane"}
        if any(f["type"] not in ("cylinder", "construction_plane", "joint_origin", "thread") for f in rest):
            return None
        bores = [f for f in rest if f["type"] == "cylinder" and f.get("plane") in planes and f["operation"] == "cut"]
        if len(bores) != 1:
            return None
        return (self.number(first["diameter"]) / 2, self.number(bores[0]["diameter"]) / 2, self.number(first["height"]))


def libraries(packages):
    for manifest in sorted(packages.glob("*/mitcad-library.json")):
        folder = manifest.parent
        entries = json.loads(manifest.read_text(encoding="utf-8"))["components"]
        yield folder, [e for e in entries if e.get("mounts")]


def kinds(entry):
    return [mount["kind"] for mount in entry["mounts"]]


def stack(packages):
    for folder, entries in libraries(packages):
        sockets = [Component(folder, e) for e in entries if kinds(e) == ["hole", "hole"]]
        nipples = [Component(folder, e) for e in entries if kinds(e) == ["shaft", "shaft"]]
        for socket in sockets:
            _, hole = socket.frames("hole")
            if hole is None or socket.other_look() is None or socket.sleeve() is None:
                continue
            for nipple in nipples:
                places, shaft = nipple.frames("shaft")
                if shaft == hole and set(places) == {1, -1} and nipple.other_look() and not (
                    socket.looks() & nipple.looks()
                ):
                    return socket, nipple
    return None


def screw(packages, but):
    for folder, entries in libraries(packages):
        if folder == but:
            continue
        for entry in entries:
            if kinds(entry) == ["shaft"]:
                found = Component(folder, entry)
                if found.other_look():
                    return found
    return None


def copy_library(source, target, components):
    """The library with these components alone; its id."""
    manifest = json.loads((source / "mitcad-library.json").read_text(encoding="utf-8"))
    chosen = [c.entry for c in components]
    manifest["components"] = chosen
    target.mkdir(parents=True)
    for entry in chosen:
        for name in (entry["path"], entry.get("preview")):
            if name:
                (target / name).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(source / name, target / name)
    if (source / "LICENSE").is_file():
        shutil.copyfile(source / "LICENSE", target / "LICENSE")
    (target / "mitcad-library.json").write_text(json.dumps(manifest, indent=1), encoding="utf-8")
    return manifest["id"]


def point(radius, z, back=False):
    """On a cylinder about z, on the side the isometric view sees, or on the
    far side of a bore, seen through its mouth."""
    at = radius / math.sqrt(2) * (-1 if back else 1)
    return f"{at:.3f},{-at:.3f},{z:.3f}"


def main():
    packages, work = Path(sys.argv[1]), Path(sys.argv[2])
    found = stack(packages)
    third = screw(packages, found[0].folder) if found else None
    if found is None or third is None:
        sys.exit("no socket and nipple of one library and screw of another with a second Material in the packages")
    socket, nipple = found
    outer, bore, height = socket.sleeve()
    places, shaft = nipple.frames("shaft")
    first = copy_library(socket.folder, work / "first", [socket, nipple])
    second = copy_library(third.folder, work / "second", [third])
    values = {
        "first_library": first,
        "second_library": second,
        # The socket's bore 3 mm under its mouth, and the middle of its
        # outside.
        "socket_mouth": point(bore, height - 3, back=True),
        "socket_side": point(outer, height / 2),
        # The nipple's upper end 2 mm under its tip, its lower frame on the
        # socket's mouth.
        "nipple_side": point(shaft / 2, height + places[1] - places[-1] - 2),
    }
    for name, component in (("socket", socket), ("nipple", nipple), ("screw", third)):
        values[f"{name}_id"] = component.entry["id"]
        values[f"{name}_name"] = component.entry["name"]
        values[f"{name}_look"] = component.other_look()
    for name, value in values.items():
        print(f"set {name} '{value}'")


if __name__ == "__main__":
    main()
