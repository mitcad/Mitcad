#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The 3MF of a Gridfinity Lidded Bin shown For Printing (mitcad#7933), read
back: tests/gridfinity/lidded-export.json writes it from a 2x1x6 bin that
lies on its side in the design, cli.gridfinity_library
(gridfinity-library-test.cmake) runs this script on it.

One object on the bed, so that a slicer keeps the bin and the lid together,
of two meshes: the bin on its feet, from the bed up 42 mm, 83.5 x 41.5 mm
wide; the lid upright on it, from 35 mm (the lowest edge of its knuckles)
to 76.5 mm, as wide as the bin and flush with its back.

  python3 gridfinity-lidded-bin-3mf.py <file.3mf>
"""

import sys
import zipfile
from xml.etree import ElementTree

NEAR = 0.05
IDENTITY = (1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0)


def fail(message):
    sys.exit(f"gridfinity-lidded-bin-3mf.py: {message}")


def local(element):
    return element.tag.split("}")[-1]


def attribute(element, name):
    """An attribute by its name without a namespace."""
    for key, value in element.attrib.items():
        if key.split("}")[-1] == name:
            return value
    return None


def matrix(element):
    text = attribute(element, "transform")
    return tuple(float(v) for v in text.split()) if text else IDENTITY


def moved(m, p):
    return tuple(p[0] * m[i] + p[1] * m[3 + i] + p[2] * m[6 + i] + m[9 + i] for i in range(3))


def read_objects(package):
    """Every object of the package's models: {(file, id): element}."""
    objects = {}
    for name in package.namelist():
        if name.lower().endswith(".model"):
            root = ElementTree.fromstring(package.read(name))
            for element in root.iter():
                if local(element) == "object":
                    objects[(name, attribute(element, "id"))] = element
    return objects


def boxes(objects, key, transforms):
    """The boxes of the object's meshes on the bed, through its components."""
    found = []
    file, _ = key
    for child in objects[key]:
        if local(child) == "mesh":
            points = []
            for vertex in child.iter():
                if local(vertex) == "vertex":
                    p = tuple(float(vertex.get(axis)) for axis in "xyz")
                    for m in transforms:
                        p = moved(m, p)
                    points.append(p)
            found.append([(min(p[i] for p in points), max(p[i] for p in points)) for i in range(3)])
        elif local(child) == "components":
            for component in child:
                path = attribute(component, "path")
                inner = (path.lstrip("/") if path else file, attribute(component, "objectid"))
                found += boxes(objects, inner, [matrix(component), *transforms])
    return found


def near(a, b):
    return abs(a - b) <= NEAR


def main():
    if len(sys.argv) != 2:
        fail("give the 3MF file")
    with zipfile.ZipFile(sys.argv[1]) as package:
        root = ElementTree.fromstring(package.read("3D/3dmodel.model"))
        objects = read_objects(package)
    items = [e for e in root.iter() if local(e) == "item"]
    if len(items) != 1:
        fail(f"{len(items)} objects on the bed, not the bin and its lid as one")
    meshes = boxes(objects, ("3D/3dmodel.model", attribute(items[0], "objectid")), [matrix(items[0])])
    if len(meshes) != 2:
        fail(f"{len(meshes)} bodies in the object, not the bin and its lid")
    told = "; ".join(" x ".join(f"{low:.3f}..{high:.3f}" for low, high in box) for box in meshes)
    bin_box, lid_box = sorted(meshes, key=lambda box: box[2][0])
    if not (near(bin_box[2][0], 0) and near(bin_box[2][1], 42)):
        fail(f"the bin does not stand on the bed, 42 mm high: {told}")
    if not (near(lid_box[2][0], 35) and near(lid_box[2][1], 76.5)):
        fail(f"the lid is not upright on the bin, 35 to 76.5 mm over the bed: {told}")
    # The object may be turned about the vertical: the width is the longer side.
    across = 0 if bin_box[0][1] - bin_box[0][0] > bin_box[1][1] - bin_box[1][0] else 1
    deep = 1 - across
    if not (near(bin_box[across][1] - bin_box[across][0], 83.5) and near(bin_box[deep][1] - bin_box[deep][0], 41.5)):
        fail(f"the bin is not 83.5 x 41.5 mm on the bed: {told}")
    if not all(near(bin_box[across][i], lid_box[across][i]) for i in range(2)):
        fail(f"the lid is not over the bin's width: {told}")
    # Its knuckles, 7 mm across, at one side of the depth: the bin's back.
    if lid_box[deep][1] - lid_box[deep][0] > 7 + NEAR or not any(
            near(bin_box[deep][i], lid_box[deep][i]) for i in range(2)):
        fail(f"the lid does not stand at the bin's back: {told}")
    print(f"one object of the bin and its lid on the bed: {told}")


if __name__ == "__main__":
    main()
