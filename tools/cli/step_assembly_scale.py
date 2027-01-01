# SPDX-License-Identifier: MIT
"""A generated STEP AP214 assembly of the scale, the nesting and the shared
sub-assemblies that a report had (mitcad#8130), for cli.step_assembly_scale,
ui-step-assembly-scale and app.ui-windows-step-assembly-scale.

Below the file's top assembly there are 6720 products and 8891 placements of
them, the deepest 11 placements down: nine sub-assemblies one in the other, 400
units spread over them and the top, and 6311 parts in the units, each a
tetrahedron of 1000 mm3. 696 of the products (96 units, 600 parts) are placed
more than once. Every placement is a quarter turn about Z and whole
millimetres, so that what is expected is exact. --part N makes the units, the
parts and the repeated placements N times fewer.

  python3 step_assembly_scale.py <file.stp> [--part N]

prints the counts of what the file holds as NAME=number lines, and a part that
is placed once, the deepest, with its place (DEEP_PART, DEEP_X, DEEP_Y, DEEP_Z).
"""

import argparse
import collections

CHAIN = 9
UNITS, SHARED_UNITS = 400, 96
PARTS, SHARED_PARTS = 6311, 600
REPEATED = 2171
VOLUME = 1000
# The tetrahedron's corners.
CORNERS = [(0, 0, 0), (30, 0, 0), (0, 20, 0), (0, 0, 10)]
TOP = "Plant"

# A placement in a parent: quarter turns about Z, then the translation.
Placement = collections.namedtuple("Placement", "turns at")


def assembly(part=1):
    """The products by name, the top first, each with the products it places
    ([] for a part) as (name, Placement)."""
    units, shared_units = UNITS // part, SHARED_UNITS // part
    parts, shared_parts = PARTS // part, SHARED_PARTS // part
    chain = [TOP] + [f"Level {i}" for i in range(1, CHAIN + 1)]
    products = {name: [] for name in chain}
    products.update({f"Unit {i}": [] for i in range(units)})
    products.update({f"Part {i}": [] for i in range(parts)})

    def place(parent, child):
        placed = products[parent]
        n = len(placed)
        placed.append((child, Placement(n % 4, (40 * (n % 25), 40 * (n // 25), 5 * (n % 7)))))

    for above, below in zip(chain, chain[1:]):
        place(above, below)
    for i in range(units):
        place(chain[i % len(chain)], f"Unit {i}")
    for i in range(parts):
        place(f"Unit {i % units}", f"Part {i}")
    # The repeated placements go round the shared products: a unit once more
    # in the top, a part in the units after its own.
    shared = shared_units + shared_parts
    for i in range(REPEATED // part):
        k = i % shared
        if k < shared_units:
            place(TOP, f"Unit {k}")
        else:
            k -= shared_units
            place(f"Unit {(k + 1 + i // shared) % units}", f"Part {k}")
    return products


def turned(turns, point):
    """The point turned by quarter turns about Z."""
    x, y, z = point
    return [(x, y, z), (-y, x, z), (-x, -y, z), (y, -x, z)][turns % 4]


def placed_parts(products):
    """Every placed copy of a part in the top: (name, turns, translation)."""
    found = []

    def walk(name, turns, at):
        for child, placement in products[name]:
            moved = tuple(a + b for a, b in zip(at, turned(turns, placement.at)))
            both = (turns + placement.turns) % 4
            if products[child]:
                walk(child, both, moved)
            else:
                found.append((child, both, moved))

    walk(TOP, 0, (0, 0, 0))
    return found


def depth(products, name=TOP):
    return max((1 + depth(products, child) for child in {c for c, _ in products[name]}), default=0)


def deepest(products):
    """A part placed once at the bottom of the nesting, and its place."""
    copies = collections.Counter(name for name, _, _ in placed_parts(products))
    bottom = next(name for name, placed in products.items()
                  if name.startswith("Unit") and any(c == name for c, _ in products[f"Level {CHAIN}"])
                  and any(copies[part] == 1 for part, _ in placed))
    part = next(part for part, _ in products[bottom] if copies[part] == 1)
    return part, next(at for name, _, at in placed_parts(products) if name == part)


def counts(products):
    below = [name for name in products if name != TOP]
    links = collections.Counter(child for placed in products.values() for child, _ in placed)
    return {
        "PRODUCTS": len(below),
        "PARTS": sum(1 for name in below if not products[name]),
        "PLACEMENTS": sum(links.values()),
        "SHARED": sum(1 for n in links.values() if n > 1),
        "DEPTH": depth(products),
        "PLACED_PARTS": len(placed_parts(products)),
    }


class Writer:
    """The entities of a STEP file as they are made."""

    def __init__(self):
        self.lines = []

    def add(self, text):
        self.lines.append(f"#{len(self.lines) + 1}={text};")
        return f"#{len(self.lines)}"


def number(value):
    return f"{value:.1f}" if value == int(value) else f"{value:.16g}"


def tetrahedron(w):
    """The faces of the tetrahedron, which all the parts' solids have."""

    def triple(kind, values):
        return w.add(f"{kind}('',({','.join(number(v) for v in values)}))")

    def unit(vector):
        length = sum(v * v for v in vector) ** 0.5
        return triple("DIRECTION", [v / length for v in vector])

    points = [triple("CARTESIAN_POINT", corner) for corner in CORNERS]
    vertices = [w.add(f"VERTEX_POINT('',{point})") for point in points]
    edges = {}
    for a, b in ((0, 1), (0, 2), (0, 3), (1, 2), (2, 3), (3, 1)):
        along = unit([q - p for p, q in zip(CORNERS[a], CORNERS[b])])
        vector = w.add(f"VECTOR('',{along},1.0)")
        line = w.add(f"LINE('',{points[a]},{vector})")
        edges[a, b] = w.add(f"EDGE_CURVE('',{vertices[a]},{vertices[b]},{line},.T.)")
    faces = []
    # Each face's corners, seen from outside against the clock, its normal
    # and a direction in it.
    for corners, normal, along in (((0, 2, 1), (0, 0, -1), (1, 0, 0)), ((0, 3, 2), (-1, 0, 0), (0, 1, 0)),
                                   ((0, 1, 3), (0, -1, 0), (1, 0, 0)), ((1, 2, 3), (2, 3, 6), (-3, 2, 0))):
        oriented = []
        for a, b in zip(corners, corners[1:] + corners[:1]):
            forward = (a, b) in edges
            edge = edges[(a, b) if forward else (b, a)]
            oriented.append(w.add(f"ORIENTED_EDGE('',*,*,{edge},{'.T.' if forward else '.F.'})"))
        loop = w.add(f"EDGE_LOOP('',({','.join(oriented)}))")
        bound = w.add(f"FACE_OUTER_BOUND('',{loop},.T.)")
        axes = w.add(f"AXIS2_PLACEMENT_3D('',{points[corners[0]]},{unit(normal)},{unit(along)})")
        plane = w.add(f"PLANE('',{axes})")
        faces.append(w.add(f"ADVANCED_FACE('',({bound}),{plane},.T.)"))
    return ",".join(faces)


def step_text(products):
    w = Writer()
    application = w.add("APPLICATION_CONTEXT('automotive design')")
    w.add(f"APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,{application})")
    product_context = w.add(f"PRODUCT_CONTEXT('',{application},'mechanical')")
    definition_context = w.add(f"PRODUCT_DEFINITION_CONTEXT('part definition',{application},'design')")
    length = w.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))")
    angle = w.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))")
    solid_angle = w.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())")
    uncertainty = w.add(
        f"UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),{length},'distance_accuracy_value','')")
    context = w.add(
        f"(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT(({uncertainty}))"
        f"GLOBAL_UNIT_ASSIGNED_CONTEXT(({length},{angle},{solid_angle}))REPRESENTATION_CONTEXT('',''))")
    up = w.add("DIRECTION('',(0.0,0.0,1.0))")
    turns = [w.add(f"DIRECTION('',({x}.0,{y}.0,0.0))") for x, y in ((1, 0), (0, 1), (-1, 0), (0, -1))]

    def axes(at, turn):
        point = w.add(f"CARTESIAN_POINT('',({','.join(number(v) for v in at)}))")
        return w.add(f"AXIS2_PLACEMENT_3D('',{point},{up},{turns[turn]})")

    origin = axes((0, 0, 0), 0)
    faces = tetrahedron(w)
    definitions, shapes, places = {}, {}, {}
    for name, placed in products.items():
        product = w.add(f"PRODUCT('{name}','{name}','',({product_context}))")
        formation = w.add(f"PRODUCT_DEFINITION_FORMATION('','',{product})")
        definitions[name] = w.add(f"PRODUCT_DEFINITION('design','',{formation},{definition_context})")
        shape = w.add(f"PRODUCT_DEFINITION_SHAPE('','',{definitions[name]})")
        if placed:
            places[name] = [axes(placement.at, placement.turns) for _, placement in placed]
            items = ",".join([origin] + places[name])
            shapes[name] = w.add(f"SHAPE_REPRESENTATION('',({items}),{context})")
        else:
            shell = w.add(f"CLOSED_SHELL('',({faces}))")
            solid = w.add(f"MANIFOLD_SOLID_BREP('{name}',{shell})")
            shapes[name] = w.add(f"ADVANCED_BREP_SHAPE_REPRESENTATION('',({origin},{solid}),{context})")
        w.add(f"SHAPE_DEFINITION_REPRESENTATION({shape},{shapes[name]})")
    link = 0
    for name, placed in products.items():
        for (child, _), place in zip(placed, places.get(name, [])):
            link += 1
            usage = w.add(f"NEXT_ASSEMBLY_USAGE_OCCURRENCE('{link}','','',{definitions[name]},{definitions[child]},$)")
            shape = w.add(f"PRODUCT_DEFINITION_SHAPE('','',{usage})")
            moved = w.add(f"ITEM_DEFINED_TRANSFORMATION('','',{origin},{place})")
            relation = w.add(
                f"(REPRESENTATION_RELATIONSHIP('','',{shapes[child]},{shapes[name]})"
                f"REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION({moved})SHAPE_REPRESENTATION_RELATIONSHIP())")
            w.add(f"CONTEXT_DEPENDENT_SHAPE_REPRESENTATION({relation},{shape})")
    return "\n".join([
        "ISO-10303-21;", "HEADER;", "FILE_DESCRIPTION((''),'2;1');",
        "FILE_NAME('','2026-01-01T00:00:00',(''),(''),'','','');",
        "FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));", "ENDSEC;", "DATA;",
        *w.lines, "ENDSEC;", "END-ISO-10303-21;", ""])


def write(path, products):
    with open(path, "w", encoding="ascii", newline="\n") as f:
        f.write(step_text(products))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("file")
    parser.add_argument("--part", type=int, default=1)
    options = parser.parse_args()
    products = assembly(options.part)
    write(options.file, products)
    for name, value in counts(products).items():
        print(f"{name}={value}")
    part, at = deepest(products)
    print(f"DEEP_PART={part}")
    for axis, value in zip("XYZ", at):
        print(f"DEEP_{axis}={value}")


if __name__ == "__main__":
    main()
