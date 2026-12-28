# SPDX-License-Identifier: MIT
"""The spars of a Wing Structure (mitcad#7196) with the real kernel.

First tests/wing_spars.json (rods, tubes, bars, caps and a web, straight,
in each panel and along the wing), then the ones it does not have:

- `tubes`: a square and a rectangular tube, the second turned: their walls,
  and the holes in the ribs with the clearance round them;
- `recesses`: turned bars let into a rib from above and from below, square to
  the bar and not to the chord;
- `custom_path`: a rod along an arc of a sketch, and the ribs it goes
  through askew and not at all;
- `conforming`: thick ribs that follow a swept, raised and tapered wing with
  a round and a cornered opening, which are the spars' own clearance volumes;
- `let_in_tapered`, `let_in_arc`: caps and bars let into thick conforming
  ribs from above and from below, where the panel tapers evenly and where its
  chord goes along an ellipse;
- `bends`: conforming ribs at the reference wing's two stations, where the
  spars' members of two panels meet at an angle.

The expected numbers are worked out here from the sizes given and from the
wing's section as wing_shapes.py has it from the airfoil's formulas: a member
is its section's area times its length, an opening is that of the section
grown by the clearance, cut square or askew.

  python3 wing-spars-test.py --cli <mitcad-cli> --work <folder> [--case NAME]
"""

import argparse
import functools
import math
import os
import re

from reported_designs import check, timed_run
from wing_shapes import (NARROWS, Panel, Station, Steps, Wing, askew, check_near, check_sound, half_plane, moments,
                         naca, reference_definition, run_cases, simpson)

HERE = os.path.dirname(os.path.abspath(__file__))
# Ribs are held by the wing's section, members by plain numbers.
RIB, MEMBER = 5e-5, 1e-6
# What the recesses take of a conforming rib, some 1000 mm3 a pair, by their
# own size: beside straight members, and beside ones that bend, which are
# within 0.005 mm of the wing's surface (docs/wings.md) and 2.2 mm deep.
RECESS, BENT_RECESS = 1e-4, 2.5e-3
# A panel of 600 mm that is the same everywhere: 2412 on 300 mm.
BEAM = Wing([Station(300, "2412"), Station(300, "2412")], [Panel(600)])
BEAM_DEFINITION = {"type": "wing", "plane": "xy", "root_chord": 300, "root_profile": naca("2412"),
                   "sections": [{"id": "p1", "span": 600}], "operation": "new_body"}


def script(cli, work):
    """tests/wing_spars.json as it is."""
    done = timed_run("wing_spars.json", [cli, "run", os.path.join(HERE, "tests", "wing_spars.json")], cwd=work)
    check(done.returncode == 0, f"wing_spars.json ({done.returncode}):\n{done.stdout[-3000:]}{done.stderr[-3000:]}")


def spar(number, section, ratio, **fields):
    """From one end of the first panel to the other at a share of the chord."""
    return {"id": f"s{number}", "section": section, "start": {"panel": "p1", "at_ratio": 0, "chord_ratio": ratio},
            "end": {"panel": "p1", "at_ratio": 1, "chord_ratio": ratio}, **fields}


def positions(*places, **fields):
    return {"id": "r1", "distribution": {"type": "positions", "positions": [
        {"id": f"x{i}", "distance": z} for i, z in enumerate(places, 1)]}, **fields}


def structure(ribs, spars, **fields):
    return {"type": "wing_structure", "source": "F1", "ribs": ribs, "spars": spars, **fields}


def face(s, body, name, area, tolerance=MEMBER):
    s.expect(query={"query": "faces", "body": body}, some={"names": [name], "area": round(area, 6)},
             tolerance=tolerance)


def apart(s, one, other, distance):
    s.expect(query={"query": "minimum_distance", "first": [{"body": one}], "second": [{"body": other}]},
             result={"distance": distance, "inside": False}, tolerance=1e-4)


def tubes(cli, work):
    """10 mm square with a wall of 1 mm, and 6 x 12 mm with 0.8 mm turned by
    8 degrees."""
    s = Steps()
    s.add(BEAM_DEFINITION)
    s.add(structure([{"id": "r1", "distribution": {"type": "count", "count": 3}, "thickness": 2}], [
        spar(1, {"type": "square_tube", "width": 10, "wall": 1}, "30 %", clearance=0.15),
        spar(2, {"type": "rectangular_tube", "width": 6, "height": 12, "wall": 0.8}, "50 %", clearance=0.1,
             rotation_angle="8 deg")]))
    s.good("F2")
    sizes = ((1, 0.30, 10, 10, 1, 0.15), (2, 0.50, 6, 12, 0.8, 0.1))
    for number, ratio, width, height, wall, _ in sizes:
        body = f"F2.b{number}000"
        inside = (width - 2 * wall, height - 2 * wall)
        # Four walls outside, four inside and the two ends.
        s.volume(body, 600 * (width * height - inside[0] * inside[1]), MEMBER, faces=10)
        x, y, _ = BEAM.middle(0.0, ratio)
        s.expect(body=body, center=[round(x, 4), round(y, 4), 300], tolerance=0.001)
        for before, (w, h) in (("", (width, height)), ("bore_", inside)):
            for name, side in (("front", h), ("rear", h), ("upper", w), ("lower", w)):
                face(s, body, f"F2:{before}{name}({number}000)", 600 * side)
        face(s, body, f"F2:start({number}000)", width * height - inside[0] * inside[1])
    holes = [(w + 2 * c) * (h + 2 * c) for _, _, w, h, _, c in sizes]
    for rib in ("1000000", "1001001", "1000001"):
        s.volume(f"F2.b{rib}", 2 * (BEAM.area(0.0) - sum(holes)), RIB, faces=13)
        for number, _, w, h, _, c in sizes:
            face(s, f"F2.b{rib}", f"F2:opening{number}_front({rib})", 2 * (h + 2 * c))
            face(s, f"F2.b{rib}", f"F2:opening{number}_upper({rib})", 2 * (w + 2 * c))
            apart(s, f"F2.b{number}000", f"F2.b{rib}", c)
    s.sound("checked", ["F2.b1000", "F2.b2000", "F2.b1001001"])
    check_sound(s.run(cli, work, "tubes")["checked"], 3, "tubes with corners")


def recesses(cli, work):
    """Each bar lies 6 mm inside its surface. What is taken of the rib is the
    strip as wide as the bar and its clearance, from the bar's inner side out
    through the surface, in the direction the bar is turned to."""
    s = Steps()
    s.add(BEAM_DEFINITION)
    s.add(structure([positions(200, thickness=2)], [
        spar(1, {"type": "rectangle", "width": 8, "height": 4}, "25 %", clearance=0.1, rotation_angle="9 deg",
             vertical={"reference": "upper", "offset": -6}, cutout={"type": "recess_upper"}),
        spar(2, {"type": "rectangle", "width": 6, "height": 5}, "45 %", clearance=0.2, rotation_angle="-7 deg",
             vertical={"reference": "lower", "offset": 6}, cutout={"type": "recess_lower"})]))
    s.good("F2")
    rib = "F2.b1000011"
    left, sheet = BEAM.area(0.0), BEAM.outline(0.0)
    for number, ratio, width, height, turned, loose, side in ((1, 0.25, 8, 4, 9, 0.1, 1), (2, 0.45, 6, 5, -7, 0.2, -1)):
        surface = BEAM.heights(0.0, ratio)[0 if side > 0 else 1]
        at = (BEAM.on_chord(0.0, ratio)[0], surface - side * 6)
        angle = math.radians(turned)
        # A positive rotation raises the edge towards the leading edge.
        aft = (math.cos(angle), -math.sin(angle))
        out = (side * math.sin(angle), side * math.cos(angle))
        part = sheet
        for way, half in ((aft, width / 2 + loose), ((-aft[0], -aft[1]), width / 2 + loose), (out, height / 2 + loose)):
            through = (at[0] - way[0] * half, at[1] - way[1] * half)
            part = half_plane(part, through, way)
        left -= moments(part)[0]
        s.volume(f"F2.b{number}000", 600 * width * height, MEMBER, faces=6)
        s.expect(body=f"F2.b{number}000", center=[round(at[0], 4), round(at[1], 4), 300], tolerance=0.001)
        # The recess' floor is the bar's inner side and the clearance, its
        # walls look at each other along the bar's width.
        floor = "lower" if side > 0 else "upper"
        face(s, rib, f"F2:opening{number}_{floor}(1000011)", 2 * (width + 2 * loose))
        for wall, sign in (("front", 1), ("rear", -1)):
            s.expect(query={"query": "faces", "body": rib, "normal": [sign * aft[0], sign * aft[1], 0],
                            "normal_tolerance": 1e-6},
                     result={"total": 1, "faces": [{"names": [f"F2:opening{number}_{wall}(1000011)"]}]})
        apart(s, f"F2.b{number}000", rib, loose)
    s.volume(rib, 2 * left, RIB)
    s.query("info", "wing_structure_info", uid="F2")
    s.sound("checked", [rib])
    a = s.run(cli, work, "recesses")
    check(a["info"]["findings"] == [], f"recesses: {a['info']['findings']}")
    kinds = [o["type"] for o in a["info"]["ribs"][0]["openings"]]
    check(kinds == ["recess_upper", "recess_lower"], f"the openings are {kinds}")
    check_sound(a["checked"], 1, "a rib with two recesses")


def custom_path(cli, work):
    """A rod of 6 mm along an arc of 1000 mm, from 100 to 500 mm out and 20 mm
    farther aft halfway. A round bar bent in a plane is its section times
    the arc its middle runs."""
    radius, aft = 1000.0, 18.0
    height = BEAM.middle(0.0, 0.30)[1]
    s = Steps()
    s.add(BEAM_DEFINITION)
    s.add({"type": "construction_plane", "definition": {"type": "offset", "plane": "xz", "distance": round(height, 6)}})
    s.cmd("sketch.create", plane="F2")

    def x(z):
        return aft - radius + math.sqrt(radius ** 2 - (z - 300) ** 2)

    # The XZ plane's own y axis runs along -Z.
    s.cmd("sketch.arc", sketch="F3", mode="three_point", start=[x(100), -100], through=[aft, -300], end=[x(500), -500])
    s.add(structure([positions(50, 160, 410, 550, thickness=2)], [
        spar(1, {"type": "rod", "diameter": 6}, "30 %", clearance=0.15,
             path={"type": "custom", "curves": {"sketch": "F3", "curves": ["c1"]}})]))
    s.good("F4")
    long = 2 * radius * math.asin(200 / radius)
    s.volume("F4.b1000", math.pi * 9 * long, 1e-5, faces=3)
    # The bar has more of itself outside its middle line than inside.
    middle = 2 * math.sin(long / 2 / radius) / long * (radius ** 2 + 9 / 4) + aft - radius
    s.expect(body="F4.b1000", center=[round(middle, 4), round(height, 4), 300], tolerance=0.001)
    whole = BEAM.area(0.0)
    for n, z in ((1, 50), (2, 160), (3, 410), (4, 550)):
        rib, hole = f"F4.b10000{10 + n}", 0.0
        if 100 < z < 500:
            slope = -(z - 300) / math.sqrt(radius ** 2 - (z - 300) ** 2)
            away = math.hypot(1, slope)
            hole = askew(3.15, (slope / away, 0.0, 1 / away), 2)
            s.query(f"distance at {z}", "minimum_distance", first=[{"body": "F4.b1000"}], second=[{"body": rib}])
        s.volume(rib, 2 * (whole - hole), RIB)
    s.query("info", "wing_structure_info", uid="F4")
    s.sound("checked", ["F4.b1000", "F4.b1000012", "F4.b1000013"])
    a = s.run(cli, work, "custom-path")
    check([len(r["openings"]) for r in a["info"]["ribs"]] == [0, 1, 1, 0], f"openings: {a['info']['ribs']}")
    check(a["info"]["findings"] == [], f"a spar on a path of its own: {a['info']['findings']}")
    check_sound(a["checked"], 3, "a spar on a path of its own")
    # The arc bulges by 0.0005 mm between a rib's two faces.
    for z in (160, 410):
        check_near(a[f"distance at {z}"]["distance"], 0.15, 0.001, f"the rod's clearance in the rib at {z} mm")


def conforming(cli, work):
    """20 mm thick ribs on a panel that is swept by 5, raised by 2 degrees and
    goes from 300 to 240 mm. The rib is what lies between its two faces of the
    wing; a straight member takes its grown section, divided by how squarely
    it goes through, times the thickness."""
    wing = Wing([Station(300, "2412"), Station(240, "2412")], [Panel(400, 5, 2)])
    s = Steps()
    s.add({"type": "wing", "plane": "xy", "root_chord": 300, "root_profile": naca("2412"), "operation": "new_body",
           "sections": [{"id": "p1", "span": 400, "chord": 240, "sweep_angle": "5 deg", "dihedral_angle": "2 deg"}]})
    s.add(structure([positions(120, 280, thickness=20, mode="conforming")], [
        spar(1, {"type": "rod", "diameter": 8}, "30 %", clearance=0.2),
        spar(2, {"type": "rectangle", "width": 4, "height": 8}, "60 %", clearance=0.1)]))
    s.good("F2")
    taken = 0.0
    for number, ratio, member, grown in ((1, 0.30, math.pi * 16, math.pi * 4.2 ** 2), (2, 0.60, 32.0, 4.2 * 8.2)):
        a, b = wing.middle(0.0, ratio), wing.middle(400.0, ratio)
        long = math.dist(a, b)
        s.volume(f"F2.b{number}000", member * long, 1e-5)
        taken += grown * 20 / (400 / long)
    for n, z in ((1, 120), (2, 280)):
        rib = f"F2.b100001{n}"
        s.volume(rib, simpson(wing.area, z - 10, z + 10, 2) - taken, 2e-4)
        s.expect(body=rib, min=[None, None, z - 10], max=[None, None, z + 10], tolerance=1e-5)
        s.expect(query={"query": "faces", "body": rib, "surface": "cylinder", "geometry": True},
                 result={"total": 1, "faces": [{"names": [f"F2:opening1_round(100001{n})"], "radius": 4.2}]})
        for name, where in (("inner", z - 10), ("outer", z + 10)):
            face(s, rib, f"F2:{name}(100001{n})", wing.area(where) - taken / 20, 1e-4)
        for wall in ("front", "rear", "upper", "lower"):
            s.expect(body=rib, has_face=f"F2:opening2_{wall}(100001{n})")
        apart(s, "F2.b1000", rib, 0.2)
        apart(s, "F2.b2000", rib, 0.1)
    s.expect(query={"query": "interference", "bodies": ["F2.b1000", "F2.b2000", "F2.b1000011", "F2.b1000012"]},
             result={"pairs": []})
    s.query("info", "wing_structure_info", uid="F2")
    s.sound("checked", ["F2.b1000011", "F2.b1000012"])
    a = s.run(cli, work, "conforming")
    check(a["info"]["findings"] == [], f"conforming ribs: {a['info']['findings']}")
    check_near(a["info"]["counts"]["openings"], 4, 0, "the openings")
    check_sound(a["checked"], 2, "conforming ribs with openings")


def unit(v):
    long = math.hypot(*v)
    return [x / long for x in v]


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


class LetIn:
    """A member that lies against one surface (`side` 1 the upper, -1 the
    lower) of a panel from 0 to `span`, without a twist: its section at each z
    and what its recess takes of a rib there. Its corners are the front and
    the rear outer one, then the rear and the front inner one."""

    def __init__(self, wing, span, side, ratio, width, height, loose, follows=False):
        self.wing, self.span, self.side, self.ratio = wing, span, side, ratio
        self.width, self.height, self.loose, self.follows = width, height, loose, follows
        self.inner = "lower" if side > 0 else "upper"
        self.ends = None if follows else [self.section(z, self.axis(0.0, span)) for z in (0.0, span)]

    @functools.lru_cache(maxsize=None)
    def points(self, z):
        return self.wing.section(z)[0 if self.side > 0 else 1]

    def surface(self, z, x=None):
        """The surface at a place across the chord, or at the member's."""
        x = self.wing.on_chord(z, self.ratio)[0] if x is None else x
        points = self.points(z)
        i = next(i for i, p in enumerate(points) if p[0] >= x and i > len(points) // 10)
        (a, b), (c, d) = points[i - 1], points[i]
        return [x, b + (d - b) * (x - a) / (c - a), z]

    def axis(self, a, b):
        ends = [self.wing.middle(z, self.ratio) for z in (a, b)]
        return unit([q - p for p, q in zip(*ends)])

    def corners(self, z):
        if self.follows:
            return self.section(z, self.axis(max(z - 0.5, 0.0), min(z + 0.5, self.span)))
        share = z / self.span
        return [[a + share * (b - a) for a, b in zip(p, q)] for p, q in zip(*self.ends)]

    def faces(self, z):
        """The recess's front, rear and floor in the section at `z`: a point,
        which way the recess lies from it, and how far a step in the section
        goes square to the face, whose edges run along the span."""
        here, step = self.corners(z), 0.5
        there = [self.corners(z + d) for d in (-step, step)]
        middle = [sum(p[k] for p in here) / 4 for k in range(2)]
        found = []
        # Each by two of its corners; the floor's are the inner ones.
        for i, j in ((0, 3), (1, 2), (3, 2)):
            across = [here[j][k] - here[i][k] for k in range(3)]
            along = [there[1][i][k] + there[1][j][k] - there[0][i][k] - there[0][j][k] for k in range(3)]
            normal = unit(cross(across, along))
            flat = math.hypot(normal[0], normal[1])
            way = (normal[0] / flat, normal[1] / flat)
            if (middle[0] - here[i][0]) * way[0] + (middle[1] - here[i][1]) * way[1] < 0:
                way = (-way[0], -way[1])
            # Square to the face the clearance, more than that in the section.
            by = self.loose / flat
            found.append(((here[i][0] - way[0] * by, here[i][1] - way[1] * by), way, flat))
        return found

    def taken(self, z):
        """The area of the wing's section that the recess takes."""
        part = self.wing.outline(z)
        for through, way, _ in self.faces(z):
            part = half_plane(part, through, way)
        return moments(part)[0]

    def floor(self, z):
        """How wide the recess's floor is, for each mm along the span as far
        as the floor leans."""
        (a, u, _), (b, v, _), (p, way, flat) = self.faces(z)
        along = (way[1], -way[0])

        def meets(q, w):
            return ((q[0] - p[0]) * w[0] + (q[1] - p[1]) * w[1]) / (along[0] * w[0] + along[1] * w[1])
        return abs(meets(b, v) - meets(a, u)) / flat


class Cap(LetIn):
    """Flat, its two outer edges on the surface; `width` and `height` (its
    thickness) are square to its axis."""

    def section(self, z, axis):
        x, along = self.wing.on_chord(z, self.ratio)[0], [1.0, 0.0, 0.0]
        for _ in range(12):
            lean = sum(p * q for p, q in zip(along, axis))
            half = self.width / 2 / math.sqrt(1 - lean * lean) * along[0]
            front, rear = self.surface(z, x - half), self.surface(z, x + half)
            along = unit([q - p for p, q in zip(front, rear)])
        normal = unit(cross(along, axis))
        inwards = [self.side * along[1], -self.side * along[0], 0.0]
        deep = self.height / abs(sum(p * q for p, q in zip(inwards, normal)))
        return [front, rear, *([p + deep * d for p, d in zip(c, inwards)] for c in (rear, front))]


class Bar(LetIn):
    """A rectangle square to its axis, its middle `INSIDE` from the surface."""
    INSIDE = 6.0

    def axis(self, a, b):
        ends = [self.surface(z) for z in (a, b)]
        return unit([q - p for p, q in zip(*ends)])

    def section(self, z, axis):
        lean = axis[0]
        along = unit([(1.0 if k == 0 else 0.0) - lean * axis[k] for k in range(3)])
        up = cross(axis, along)
        x, y, _ = self.surface(z)
        out = []
        for a, b in ((-1, 1), (1, 1), (1, -1), (-1, -1)):
            p = [a * self.width / 2 * along[k] + b * self.side * self.height / 2 * up[k] for k in range(3)]
            # Along the axis into the section at z.
            out.append([p[k] - axis[k] * p[2] / axis[2] + (x, y - self.side * self.INSIDE, z)[k] for k in range(3)])
        return out


def let_in(cli, work, name, wing, chord, follow):
    """An upper and a lower cap, then an upper and a lower bar, in ribs 20 mm
    thick at 120 and 280 mm of a panel of 400 mm. `follow`: the caps bend with
    the wing. The same ribs without a spar tell how much each pair takes: the
    wing's section beyond the recess's floor and between its walls, each the
    clearance away from the member's own face, along the rib's thickness."""
    s, span, places = Steps(), 400.0, (120, 280)
    s.add({"type": "wing", "plane": "xy", "root_chord": 300, "root_profile": naca("2412"), "operation": "new_body",
           "sections": [{"id": "p1", "span": 400, "sweep_angle": "5 deg", "dihedral_angle": "2 deg", **chord}]})
    ribs = [positions(*places, thickness=20, mode="conforming")]
    s.add(structure(ribs, []))
    s.good("F2")
    path = {"path": {"type": "follow"}} if follow else {}
    caps = [Cap(wing, span, side, 0.30, 10, 2, 0.15, follow) for side in (1, -1)]
    bars = [Bar(wing, span, side, 0.45, 6, 4, 0.2) for side in (1, -1)]
    s.add(structure(ribs, [
        spar(n, {"type": f"{which}_cap", "width": 10, "thickness": 2}, "30 %", clearance=0.15,
             cutout={"type": f"recess_{which}"}, **path) for n, which in ((1, "upper"), (2, "lower"))]))
    s.good("F3")
    s.add(structure(ribs, [
        spar(n, {"type": "rectangle", "width": 6, "height": 4}, "45 %", clearance=0.2,
             cutout={"type": f"recess_{which}"}, vertical={"reference": which, "offset": offset})
        for n, which, offset in ((1, "upper", -Bar.INSIDE), (2, "lower", Bar.INSIDE))]))
    s.good("F4")
    for n, z in enumerate(places, 1):
        whole = simpson(wing.area, z - 10, z + 10, 8)
        s.volume(f"F2.b100001{n}", whole, 2e-4)
        for uid, pair in (("F3", caps), ("F4", bars)):
            rib = f"{uid}.b100001{n}"
            s.expect(body=rib, min=[None, None, z - 10], max=[None, None, z + 10], tolerance=1e-5)
            for end, at in (("inner", z - 10), ("outer", z + 10)):
                face(s, rib, f"{uid}:{end}(100001{n})", wing.area(at) - sum(m.taken(at) for m in pair), 1e-4)
            for number, member in enumerate(pair, 1):
                s.query(f"apart {rib} {number}", "minimum_distance", first=[{"body": f"{uid}.b{number}000"}],
                        second=[{"body": rib}])
                if not member.follows:
                    face(s, rib, f"{uid}:opening{number}_{member.inner}(100001{n})",
                         simpson(member.floor, z - 10, z + 10, 2), 2e-4)
    ribs = [f"{uid}.b100001{n}" for uid in ("F3", "F4") for n in (1, 2)]
    for rib in ["F2.b1000011", "F2.b1000012", *ribs]:
        s.query(f"volume {rib}", "properties", bodies=[rib])
    for rib in ribs:
        s.query(f"faces {rib}", "faces", body=rib)
        s.query(f"in the wing {rib}", "interference", bodies=["F1.b0", rib])
    s.query("F3", "wing_structure_info", uid="F3")
    s.query("F4", "wing_structure_info", uid="F4")
    s.sound("checked", ribs)
    a = s.run(cli, work, name)

    def volume(rib):
        return a[f"volume {rib}"]["bodies"][0]["volume"]

    for uid, pair in (("F3", caps), ("F4", bars)):
        check(a[uid]["findings"] == [], f"{name}, {uid}: {a[uid]['findings']}")
        kinds = [[o["type"] for o in r["openings"]] for r in a[uid]["ribs"]]
        check(kinds == [["recess_upper", "recess_lower"]] * 2, f"{name}, {uid}: the openings are {kinds}")
        for n, z in enumerate(places, 1):
            rib = f"{uid}.b100001{n}"
            taken = sum(simpson(m.taken, z - 10, z + 10, 4) for m in pair)
            check_near(volume(f"F2.b100001{n}") - volume(rib), taken,
                       (BENT_RECESS if pair[0].follows else RECESS) * taken, f"{name}: what is taken of {rib}")
            # A floor and two walls for each, and nothing that closes it on
            # its outer side; the pieces of one that bends are numbered.
            names = {re.sub(r"\d*\(.*", "", f["names"][0])
                     for f in a[f"faces {rib}"] if ":opening" in f["names"][0]}
            wanted = {f"{uid}:opening{k}_{face}" for k, m in enumerate(pair, 1) for face in ("front", "rear", m.inner)}
            check(names == wanted, f"{name}: {rib} has the opening's faces {sorted(names)}")
            for number, member in enumerate(pair, 1):
                check_near(a[f"apart {rib} {number}"]["distance"], member.loose, 1e-3 if member.follows else 1e-4,
                           f"{name}: {rib} and its spar {number}")
            # What the wing and the rib share is the rib.
            shared = sum(p["volume"] for p in a[f"in the wing {rib}"]["pairs"])
            check_near(shared, volume(rib), 1e-5 * volume(rib), f"{name}: {rib} inside the wing")
    check_sound(a["checked"], 4, f"{name}: conforming ribs with recesses")


def let_in_tapered(cli, work):
    """From 300 to 200 mm evenly: the surfaces are straight along the span,
    and so are the caps on them."""
    let_in(cli, work, "let-in-tapered", Wing([Station(300, "2412"), Station(200, "2412")], [Panel(400, 5, 2)]),
           {"chord": 200}, False)


def let_in_arc(cli, work):
    """From 300 to 150 mm along an ellipse: the caps bend with the surfaces,
    the straight bars lie deeper in the middle than at their ends."""
    let_in(cli, work, "let-in-arc",
           Wing([Station(300, "2412"), Station(150, "2412")], [Panel(400, 5, 2, NARROWS)]),
           {"chord": 150, "chord_distribution": {"type": "elliptical"}}, True)


def bends(cli, work):
    """The panels of the reference wing are swept by 0, 10 and 25 degrees and
    raised by 2, 5 and 12: a member in each panel turns by some 10 and 16
    degrees at the two stations, in the middle of a rib of 3 mm (mitcad#7391).
    The rib is the clearance away from the members on both sides, and its
    openings have no faces but the ones along the two members."""
    s = Steps()
    s.add(reference_definition())

    def through(ratio):
        return {"end": {"panel": "p3", "at_ratio": 1, "chord_ratio": ratio}, "path": {"type": "per_panel"}}

    s.add(structure([positions(400, 750, thickness=3, mode="conforming")], [
        spar(1, {"type": "tube", "diameter": 12, "wall": 1}, "30 %", clearance=0.15, **through("30 %")),
        spar(2, {"type": "rectangle", "width": 6, "height": 4}, "65 %", clearance=0.2, **through("65 %")),
        spar(3, {"type": "rectangle", "width": 3, "height": 6}, "50 %", clearance=0.1, **through("50 %"))]))
    s.good("F2")
    ribs = ("F2.b1000011", "F2.b1000012")
    for panel, rib in enumerate(ribs, 1):
        for member in (panel, panel + 1):
            apart(s, f"F2.b{1000 + member}", rib, 0.15)
            apart(s, f"F2.b{2000 + member}", rib, 0.2)
            apart(s, f"F2.b{3000 + member}", rib, 0.1)
        s.query(f"faces {rib}", "faces", body=rib)
    s.sound("checked", ribs)
    a = s.run(cli, work, "bends")
    wanted = {"F2:opening1_round",
              *(f"F2:opening{bar}_{side}" for bar in (2, 3) for side in ("front", "lower", "rear", "upper"))}
    for rib in ribs:
        names = {re.sub(r"\d*\(.*", "", f["names"][0]) for f in a[f"faces {rib}"] if ":opening" in f["names"][0]}
        check(names == wanted, f"bends: {rib} has the openings' faces {sorted(names)}")
    check_sound(a["checked"], 2, "conforming ribs on a bend")


CASES = (script, tubes, recesses, custom_path, conforming, let_in_tapered, let_in_arc, bends)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", help="only this one (more than once: these)")
    run_cases(CASES, parser.parse_args())


if __name__ == "__main__":
    main()
