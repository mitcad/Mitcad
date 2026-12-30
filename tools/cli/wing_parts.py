# SPDX-License-Identifier: MIT
"""The one design of the tests of a wing's edge stock, skins, lightening,
joints, control surfaces and production (mitcad#7785), and what they ask of
it.

Two panels of 400 and 300 mm with dihedrals of 2 and 8 degrees, chords of
300, 240 and 180 mm, NACA 2412 throughout, the tip turned by -2 degrees; ribs
of balsa at most 100 mm apart, the root's of plywood; a 10 mm tube at 30 % and
a bar of 3 by 6 mm at 65 % of the chord, each straight in every panel. Every
value a test changes is a named parameter. `wing()` is the same wing in
wing_shapes.py, which measures it from the airfoils' formulas.
"""

import bisect
import copy
import json
import math
import os
import struct

from reported_designs import check
from wing_shapes import Panel, Station, Steps, Wing, half_plane, moments, naca, profile, simpson

SPANS, CHORDS, DIHEDRALS, TWIST = (400.0, 300.0), (300.0, 240.0, 180.0), (2.0, 8.0), -2.0
WHOLE = [{"panel": "p1", "at_ratio": 0}, {"panel": "p2", "at_ratio": 1}]
# The ribs from the root, by the ends of their keys and their bodies.
RIBS = {"root": 1000000, "p1.1": 1001001, "p1.2": 1001002, "p1.3": 1001003, "p1": 1001000,
        "p2.1": 1002001, "p2.2": 1002002, "tip": 1000001}
PLACES = {"root": 1.0, "p1.1": 100.0, "p1.2": 200.0, "p1.3": 300.0, "p1": 400.0,
          "p2.1": 500.0, "p2.2": 600.0, "tip": 699.0}
SPARS = {"s1": (1001, 1002), "s2": (2001, 2002)}
EDGE, SKIN, JOINT, CONTROL = 1, 2, 3, 4


def wing(root="2412"):
    chords = zip(CHORDS, (root, "2412", "2412"), (0.0, 0.0, TWIST))
    return Wing([Station(*one) for one in chords],
                [Panel(span, 0.0, up) for span, up in zip(SPANS, DIHEDRALS)])


def wing_definition(**fields):
    made = {"type": "wing", "plane": "xy", "root_chord": "RootChord = 300 mm", "root_profile": naca("2412"),
            "sections": [
                {"id": "p1", "name": "Inner", "span": "400 mm", "dihedral_angle": "InnerDihedral = 2 deg",
                 "chord": "240 mm", "profile": naca("2412")},
                {"id": "p2", "name": "Outer", "span": "300 mm", "dihedral_angle": "OuterDihedral = 8 deg",
                 "chord": "180 mm", "incidence_angle": "Twist = -2 deg", "profile": naca("2412")}],
            "operation": "new_body"}
    made.update(fields)
    return made


def spar(number, name, section, place, clearance, material):
    return {"id": f"s{number}", "name": name, "section": section,
            "start": {"panel": "p1", "at_ratio": 0, "chord_ratio": place[0]},
            "end": {"panel": "p2", "at_ratio": 1, "chord_ratio": place[1]},
            "path": {"type": "per_panel"}, "clearance": clearance, "material": material}


def structure_definition(**fields):
    """The ribs and the spars, with the lists of `fields` beside them."""
    made = {"type": "wing_structure", "source": "F1",
            "ribs": [{"id": "r1", "distribution": {"type": "max_spacing", "spacing": "RibSpacing = 100 mm"},
                      "thickness": "RibThickness = 2 mm", "material": "wood_balsa"}],
            "overrides": [{"rib": "r1:root", "material": "plywood_birch"}],
            "spars": [spar(1, "Main Spar", {"type": "tube", "diameter": "10 mm", "wall": "1 mm"},
                           ("SparPlace = 30 %", "SparPlace"), "0.1 mm", "carbon_fiber"),
                      spar(2, "Rear Spar", {"type": "rectangle", "width": "3 mm", "height": "6 mm"},
                           ("65 %", "65 %"), "0.1 mm", "wood_spruce")]}
    made.update(copy.deepcopy(fields))
    return made


def rib(key):
    return f"F2.b{RIBS[key]}"


def part(kind, number, panel, piece=0, mirrored=False):
    """The body of a part beside the ribs and spars (docs/wings.md, "Numbers
    and names")."""
    side = 5 * 10 ** 7 if mirrored else 0
    return f"F2.b{10 ** 9 + kind * 10 ** 8 + side + number * 10 ** 5 + panel * 100 + piece}"


def started(**fields):
    """The steps that make the wing (F1) and its structure (F2)."""
    s = Steps()
    s.add(wing_definition())
    s.add(structure_definition(**fields))
    return s


def refused(s, definition, words, uid="F2"):
    """The edit is refused with these words, and leaves the design as it is."""
    s.expect(command={"cmd": "edit_feature", "uid": uid, "def": definition}, error_contains=words)


def set_value(s, name, expression):
    s.cmd("set_parameter", name=name, expression=expression)


# ---- what the answers say ----

def volumes(answer):
    """The bodies' volumes by uid, of `bodies` with `volumes`."""
    rows = answer["bodies"] if isinstance(answer, dict) else answer
    return {row["uid"]: row["volume"] for row in rows}


def overlaps(answer, least=0.1):
    """The pairs of an `interference` answer, with their volumes in mm3. Two
    faces of 100 mm2 that touch are at most a micrometer in each other.

    Of a rib and the skin that lies on it the faces are one surface made twice,
    and there are pairs of them that the overlap cannot be computed for. The
    tests look at their distance and the ribs' volumes besides."""
    left_out = answer.get("uncomputed") or []
    numbers = [sorted(int(pair[end].split(".b")[1]) for end in "ab") for pair in left_out]
    known = [10 ** 6 <= rib < 2 * 10 ** 6 and other // 10 ** 8 == 10 + SKIN for rib, other in numbers]
    check(all(known), f"overlaps that could not be computed: {left_out}")
    return {tuple(sorted((p["a"], p["b"]))): p["volume"] for p in answer["pairs"] if p["volume"] > least}


def boxes(answer):
    """The bodies' boxes by uid, of `bodies` with `bbox`."""
    rows = answer["bodies"] if isinstance(answer, dict) else answer
    return {row["uid"]: row["bbox"] for row in rows}


def _written(work, key, body):
    return os.path.join(work, f"{key} {body}.stl".replace(" ", "-"))


def ask_inside(s, key, bodies):
    """Writes what `check_inside` reads. (The overlap with the wing says less:
    the faces of what is made to the wing lie in the wing's own, and a body
    that stands out by nothing has no overlap to rely on.)"""
    for body in bodies:
        s.cmd("export", path=os.path.basename(_written("", key, body)), format="stl", bodies=[body])


def _points(path):
    """The corners of a binary STL file's triangles, each once."""
    with open(path, "rb") as f:
        data = f.read()
    count = struct.unpack_from("<I", data, 80)[0]
    check(count and len(data) == 84 + 50 * count, f"{path}: {len(data)} bytes for {count} triangles")
    return {struct.unpack_from("<3f", data, 84 + 50 * t + 12 * c) for t in range(count) for c in (1, 2, 3)}


DRAWN_IN = 300  # pieces of each surface that `_out` compares with


def _out(shape, p):
    """How far a point stands out of the wing's section there, 0 inside. It is
    seen from the chord, and only the pieces of the two surfaces beside it are
    looked at: a body has tens of thousands of points."""
    z = min(abs(p[2]), shape.half_span)
    panel, share = shape.where(z)
    chord, angle, (x0, y0) = shape.chord(z, panel), math.radians(shape.angle(z, panel)), shape.quarter(z, panel)
    cos, sin = math.cos(angle), math.sin(angle)
    x, y = p[0] - x0, p[1] - y0
    x, y = x * cos - y * sin + 0.25 * chord, x * sin + y * cos
    one, other = shape.stations[panel], shape.stations[panel + 1]
    u, v = (1 - share) * one.chord, share * other.chord
    # The formulas' points are at the squares of even steps.
    at = min(int(DRAWN_IN * math.sqrt(max(x, 0.0) / chord)), DRAWN_IN)
    ends, worst = [], abs(p[2]) - z
    for up, near, far in zip((1.0, -1.0), profile(one.code, DRAWN_IN), profile(other.code, DRAWN_IN)):
        def on(k, near=near, far=far):
            return u * near[k][0] + v * far[k][0], u * near[k][1] + v * far[k][1]
        ends.append(on(DRAWN_IN))
        first, last = max(at - 4, 0), min(at + 5, DRAWN_IN)
        best, (ax, ay) = None, on(first)
        for k in range(first + 1, last + 1):
            bx, by = on(k)
            ux, uy = bx - ax, by - ay
            t = min(max(((x - ax) * ux + (y - ay) * uy) / (ux * ux + uy * uy), 0.0), 1.0)
            far_off = math.hypot(x - ax - t * ux, y - ay - t * uy)
            if best is None or far_off < best[0]:
                best = far_off, up * (ux * (y - ay) - uy * (x - ax)) > 0
            ax, ay = bx, by
        worst = max(worst, best[0] if best[1] else -best[0])
    # Behind the trailing edge, a short line from the lower to the upper end.
    (ax, ay), (bx, by) = ends
    return max(worst, ((x - bx) * (ay - by) - (y - by) * (ax - bx)) / math.hypot(ax - bx, ay - by))


def check_inside(work, key, bodies, shape, within=0.005):
    """Nothing of a body stands out of the wing's outer shape: every point of
    its surface lies in the wing's section there, by the airfoils' formulas."""
    for body in bodies:
        worst, at = max((_out(shape, p), p) for p in _points(_written(work, key, body)))
        check(worst <= within, f"{key}: {body} stands {worst:.4f} mm out of the wing at {at}")


def bodies_of(info):
    """Every body the answer tells, with the list it is in. A list that the
    structure does not have is null."""
    rows = [(one["uid"], "ribs") for one in info["ribs"]]
    for kind in ("spars", "edges", "skins", "joints", "controls"):
        rows += [(member["uid"], kind) for one in info.get(kind) or [] for member in one["members"]]
    return dict(rows)


def kinds(info, kind):
    return [f for f in info["findings"] if f["kind"] == kind]


def check_clean(info, what):
    check(not info.get("error"), f"{what}: {info.get('error')}")
    found = [(f["kind"], f.get("rib"), f["message"], f.get("amount")) for f in info["findings"]]
    check(not found, f"{what}: {json.dumps(found)[:1500]}")


# ---- the sections' areas ----

def between(shape, z, start, end):
    """The area of the wing's section from `start` to `end` mm behind its
    leading edge, along the chord."""
    upper, lower = shape.shape(z)
    points, nose = lower + upper[::-1], -0.25 * shape.chord(z)
    if start is not None:
        points = half_plane(points, (nose + start, 0.0), (1.0, 0.0))
    if end is not None:
        points = half_plane(points, (nose + end, 0.0), (-1.0, 0.0))
    return moments(points)[0]


def slab(shape, panel, start, end, steps=8):
    """The volume of a panel's piece between two distances from the leading
    edge, each a function of z or None."""
    first = sum(SPANS[:panel])
    at = (lambda f, z: None if f is None else f(z))
    return simpson(lambda z: between(shape, z, at(start, z), at(end, z)), first, first + SPANS[panel], steps)


def held(shape, z, outline):
    """The area of the wing's section inside a convex outline, whose points
    run counter-clockwise, aft of the nose and above the chord."""
    upper, lower = shape.shape(z)
    points, nose = lower + upper[::-1], -0.25 * shape.chord(z)
    for (a, b), (c, d) in zip(outline, outline[1:] + outline[:1]):
        points = half_plane(points, (nose + a, b), (b - d, c - a))
    return moments(points)[0]


FAR = 15.0


def _from_points(points, line):
    """The least distance from points to a closed line, both flat; FAR when
    nothing is nearer."""
    first, last = min(p[0] for p in line) - FAR, max(p[0] for p in line) + FAR
    points = sorted(p for p in points if first <= p[0] <= last)
    if not points:
        return FAR
    xs, best = [p[0] for p in points], FAR
    for (ax, ay), (bx, by) in zip(line, line[1:] + line[:1]):
        ux, uy = bx - ax, by - ay
        long = ux * ux + uy * uy
        # Only the points that can be nearer than the nearest one so far.
        near = slice(bisect.bisect_left(xs, min(ax, bx) - best), bisect.bisect_right(xs, max(ax, bx) + best))
        for x, y in points[near]:
            t = 0.0 if long == 0 else min(max(((x - ax) * ux + (y - ay) * uy) / long, 0.0), 1.0)
            best = min(best, math.hypot(x - ax - t * ux, y - ay - t * uy))
    return best


def apart(one, other):
    """The least distance between two closed lines that do not cross, seen
    along the span; FAR when it is more."""
    one, other = ([(p[0], p[1]) for p in line] for line in (one, other))
    return min(_from_points(one, other), _from_points(other, one))


def area_of(line):
    """What a closed line in a rib's plane holds."""
    return abs(moments([(p[0], p[1]) for p in line])[0])
