# SPDX-License-Identifier: MIT
"""Readers of the 3MF and binary STL files MitCad writes, for the tests of
linked assemblies (mitcad#7906): not MitCad's own, so that a fault its
writer and reader share shows.

Each stops the test at the first fault in the file itself: a reference (an
object, a component, a build item, a color, a triangle's corner) to what is
not there, a number that is none, a placement that is not a rigid one, an
STL file of another length than its facets', one that slicers take for text.
What the file should hold is the test's to compare.

A large file is read as it comes: of a 3MF mesh only its corners are kept,
24 bytes each, for the box of its placements, of an STL file nothing.
"""

import array
import itertools
import math
import os
import struct
import sys
import xml.parsers.expat
import zipfile

CORE = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02"
IDENTITY = (1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0)


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


class Box:
    def __init__(self, low=(math.inf,) * 3, high=(-math.inf,) * 3):
        self.min = list(low)
        self.max = list(high)

    def add(self, points):
        for axis, values in enumerate(zip(*points)):
            self.min[axis] = min(self.min[axis], min(values))
            self.max[axis] = max(self.max[axis], max(values))

    def join(self, other):
        self.add([other.min, other.max])

    def far(self, other):
        """The most two boxes' sides are apart."""
        return max(abs(a - b) for a, b in zip(self.min + self.max, other.min + other.max))

    def past(self, other):
        """How far this box reaches out of the other."""
        return max([a - b for a, b in zip(other.min, self.min)] +
                   [b - a for a, b in zip(other.max, self.max)])

    def __str__(self):
        return " x ".join(f"{b - a:.2f}" for a, b in zip(self.min, self.max)) + " mm from " + \
            ", ".join(f"{a:.2f}" for a in self.min)


def moved(transform, p):
    """`p` at a 3MF transform: twelve numbers, row vectors."""
    return tuple(p[0] * transform[i] + p[1] * transform[3 + i] + p[2] * transform[6 + i] +
                 transform[9 + i] for i in range(3))


def six_volumes(a, b, c):
    return (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) +
            a[2] * (b[0] * c[1] - b[1] * c[0]))


class Part:
    """An object of a 3MF file: a mesh, or components."""

    def __init__(self, name):
        self.name = name
        self.points = []  # the corners; x, y, z after one another once read
        self.triangles = 0
        self.collapsed = 0  # triangles with two corners at one point
        self.volume = 0.0
        self.components = []  # (object id, transform)

    def box(self, transform=IDENTITY):
        box = Box()
        flat = iter(self.points)
        box.add([moved(transform, p) for p in zip(flat, flat, flat)])
        return box


class ThreeMf:
    """A 3MF file's core model, checked as it is read."""

    def __init__(self, path):
        self.name = os.path.basename(path)
        self.size = os.path.getsize(path)
        self.unit = None
        self.materials = {}  # group: how many colors
        self.objects = {}  # id: Part
        self.items = []  # the build: (object id, transform)
        self.object = None
        self.group = None
        parser = xml.parsers.expat.ParserCreate(namespace_separator=" ")
        parser.StartElementHandler = self.start
        with zipfile.ZipFile(path) as archive:
            rels = archive.read("_rels/.rels").decode()
            check('Target="/3D/3dmodel.model"' in rels, f"{self.name}: no model in the relationships")
            self.model_size = archive.getinfo("3D/3dmodel.model").file_size
            # Read to its end, the entry's checksum is checked too.
            with archive.open("3D/3dmodel.model") as f:
                parser.ParseFile(f)
        self.close_object()
        check(self.items, f"{self.name}: nothing to build")

    def close_object(self):
        """The object read so far is whole."""
        part, self.object = self.object, None
        if part is None:
            return
        check(bool(part.triangles) != bool(part.components),
              f"{self.name}: {part.name}: not either a mesh or components")
        part.points = array.array("d", itertools.chain.from_iterable(part.points))
        check(all(map(math.isfinite, part.points)), f"{self.name}: {part.name}: a corner that is no number")
        part.volume /= 6.0

    def transform(self, attributes):
        text = attributes.get("transform")
        if text is None:
            return IDENTITY
        t = tuple(map(float, text.split()))
        check(len(t) == 12 and all(map(math.isfinite, t)), f"{self.name}: a transform of {text!r}")
        check(abs(six_volumes(t[0:3], t[3:6], t[6:9]) - 1.0) < 1e-4,
              f"{self.name}: a placement that is not rigid: {text}")
        return t

    def material(self, group, index):
        check(0 <= int(index) < self.materials.get(group, 0), f"{self.name}: a color that is not there")

    def start(self, name, attributes):
        name = name.removeprefix(CORE + " ")
        if name == "vertex":
            self.object.points.append((float(attributes["x"]), float(attributes["y"]),
                                       float(attributes["z"])))
        elif name == "triangle":
            part = self.object
            points = part.points
            i, j, k = int(attributes["v1"]), int(attributes["v2"]), int(attributes["v3"])
            if not (0 <= i < len(points) and 0 <= j < len(points) and 0 <= k < len(points)):
                check(False, f"{self.name}: {part.name}: a triangle of a corner that is not there")
            a, b, c = points[i], points[j], points[k]
            part.triangles += 1
            if a == b or b == c or c == a:
                part.collapsed += 1
            # From the mesh's first corner, for the numbers' sake.
            x, y, z = points[0]
            part.volume += six_volumes((a[0] - x, a[1] - y, a[2] - z), (b[0] - x, b[1] - y, b[2] - z),
                                       (c[0] - x, c[1] - y, c[2] - z))
            if "pid" in attributes:
                self.material(attributes["pid"], attributes.get("p1", "0"))
        elif name == "component":
            # An object before this one, as the format asks.
            check(attributes["objectid"] in self.objects and
                  self.objects[attributes["objectid"]] is not self.object,
                  f"{self.name}: a component of an object that is not there")
            self.object.components.append((attributes["objectid"], self.transform(attributes)))
        elif name == "object":
            self.close_object()
            check(attributes["id"] not in self.objects, f"{self.name}: two objects of one id")
            if "pid" in attributes:
                self.material(attributes["pid"], attributes["pindex"])
            self.object = Part(attributes.get("name", ""))
            self.objects[attributes["id"]] = self.object
        elif name == "base":
            self.materials[self.group] += 1
        elif name == "basematerials":
            self.group = attributes["id"]
            self.materials[self.group] = 0
        elif name == "item":
            self.close_object()
            check(attributes["objectid"] in self.objects,
                  f"{self.name}: a build item of an object that is not there")
            self.items.append((attributes["objectid"], self.transform(attributes)))
        elif name == "model":
            self.unit = attributes.get("unit", "millimeter")

    def placed(self):
        """The one build item's meshes in the file's order, each with its
        placements; every mesh of the file has one."""
        check(self.unit == "millimeter", f"{self.name}: in {self.unit}")
        check(len(self.items) == 1 and self.items[0][1] == IDENTITY,
              f"{self.name}: {len(self.items)} build items, or one that is moved")
        places = {}
        for key, transform in self.objects[self.items[0][0]].components:
            check(self.objects[key].triangles > 0, f"{self.name}: a component without a mesh")
            places.setdefault(key, []).append(transform)
        meshes = [key for key, part in self.objects.items() if part.triangles]
        check(set(meshes) == set(places), f"{self.name}: a mesh that is placed nowhere")
        return [(self.objects[key], places[key]) for key in meshes]


class Stl:
    """A binary STL file."""

    def __init__(self, path):
        self.name = os.path.basename(path)
        self.size = os.path.getsize(path)
        check(self.size >= 84, f"{self.name}: {self.size} bytes")
        with open(path, "rb") as f:
            start = f.read(212)
            self.facets = struct.unpack_from("<I", start, 80)[0]
            check(self.facets > 0, f"{self.name}: no facets")
            check(self.size == 84 + 50 * self.facets, f"{self.name}: {self.size} bytes for {self.facets} facets")
            check(not start.startswith(b"solid"), f"{self.name}: starts as a text file")
            # Slicers look for a byte over 127 in the first 128 after the
            # count and read a file without one as text.
            check(max(start[84:]) > 127, f"{self.name}: slicers take its start for text")
            self.box, self.collapsed, six = Box(), 0, 0.0
            x, y, z = struct.unpack_from("<3f", start, 96)
            f.seek(84)
            while block := f.read(50 * 50000):
                chunk = list(struct.iter_unpack("<12fH", block))
                check(all(map(math.isfinite, itertools.chain.from_iterable(chunk))),
                      f"{self.name}: a facet that is no number")
                for i in (3, 6, 9):
                    self.box.add([c[i:i + 3] for c in chunk])
                for c in chunk:
                    p, q, r = c[3:6], c[6:9], c[9:12]
                    self.collapsed += p == q or q == r or r == p
                    # From the first corner, for the numbers' sake.
                    six += six_volumes((p[0] - x, p[1] - y, p[2] - z), (q[0] - x, q[1] - y, q[2] - z),
                                       (r[0] - x, r[1] - y, r[2] - z))
        self.volume = six / 6.0
