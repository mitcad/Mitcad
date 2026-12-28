#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Reference numbers of the Wing Structure feature's tests (mitcad#7196).

    python3 -I tools/wing-structure-reference.py [CASE...]

Computes what the ribs, the openings and the spars of the tests' wings
measure, from the definitions of docs/wings.md and independently of
core/wing: the airfoils' points come from tools/airfoil-reference.py's
formulas, every section, skin and opening is a polygon of many points, a
flat rib is its middle section's area times its thickness, and a spar's
member its section square to its axis times its length. These are computed
values, not published ones.

The cases: C is the ticket's example (a half of 600 and 400 mm, chords 300, 240
and 150, NACA 2412, 2412 and 0012, a 12 mm tube at 30 % and a 3 x 6 mm bar at
65 %), D the same after its edits, and the wings of geometry.wing_ribs and
geometry.wing_spars.

Columns of a rib: its place, its volume, its center of mass, the length of
its outline in the hole for each spar and the least material left round it.
"""
import bisect
import functools
import importlib.util
import math
import pathlib
import sys
from decimal import Decimal, getcontext

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("airfoil", HERE / "airfoil-reference.py")
airfoil = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(airfoil)
getcontext().prec = 25

COUNT = 1500
PLACES = [(i / COUNT) ** 2 for i in range(COUNT + 1)]
ROUND = 7200


@functools.lru_cache(maxsize=None)
def surfaces(code, station):
    """xu, yu, xl, yl on a chord of 1 at a station of the mean line."""
    return tuple(float(v) for v in airfoil.surfaces(code, Decimal(station), "0.1015"))


def add(a, b, by=1.0):
    return tuple(p + by * q for p, q in zip(a, b))


def dot(a, b):
    return sum(p * q for p, q in zip(a, b))


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def unit(a):
    return tuple(p / math.sqrt(dot(a, a)) for p in a)


class Wing:
    """`stations`: chord, profile, incidence in degrees; `panels`: span,
    sweep and dihedral in degrees, all about the quarter chord."""

    def __init__(self, stations, panels):
        self.stations, self.panels = stations, panels
        self.z = [0.0]
        self.at = [(0.0, 0.0)]
        for span, sweep, dihedral in panels:
            x, y = self.at[-1]
            self.at.append((x + span * math.tan(math.radians(sweep)),
                            y + span * math.tan(math.radians(dihedral))))
            self.z.append(self.z[-1] + span)

    def panel(self, z):
        """The panel a place lies in, the inner one at a boundary."""
        return min(max(bisect.bisect_left(self.z, z) - 1, 0), len(self.panels) - 1)

    def share(self, z, panel):
        return (z - self.z[panel]) / (self.z[panel + 1] - self.z[panel])

    def chord(self, z):
        i = self.panel(z)
        a, b = self.stations[i][0], self.stations[i + 1][0]
        return a + self.share(z, i) * (b - a)

    def placed(self, z, x, y, panel=None):
        """A point on the chord line's axes, from the quarter chord."""
        i = self.panel(z) if panel is None else panel
        s = self.share(z, i)
        angle = math.radians(self.stations[i][2]
                             + s * (self.stations[i + 1][2] - self.stations[i][2]))
        x0, y0 = (p + s * (q - p) for p, q in zip(self.at[i], self.at[i + 1]))
        return (x0 + x * math.cos(angle) + y * math.sin(angle),
                y0 - x * math.sin(angle) + y * math.cos(angle), z)

    def surface(self, z, station, upper, panel=None):
        """The point of a surface at a station of the mean line."""
        i = self.panel(z) if panel is None else panel
        s = self.share(z, i)
        (a, code_a, _), (b, code_b, _) = self.stations[i], self.stations[i + 1]
        k = 0 if upper else 2
        p, q = surfaces(code_a, station), surfaces(code_b, station)
        chord = a + s * (b - a)
        return self.placed(z, (1 - s) * a * p[k] + s * b * q[k] - 0.25 * chord,
                           (1 - s) * a * p[k + 1] + s * b * q[k + 1], i)

    def on_chord(self, z, ratio, upper):
        """The point of a surface above or below a share of the chord."""
        i = self.panel(z)
        s = self.share(z, i)
        (a, code_a, _), (b, code_b, _) = self.stations[i], self.stations[i + 1]
        k = 0 if upper else 2
        chord = a + s * (b - a)

        def along(station):
            return ((1 - s) * a * surfaces(code_a, station)[k]
                    + s * b * surfaces(code_b, station)[k]) / chord

        low, high = 0.0, 1.0
        for _ in range(52):
            middle = 0.5 * (low + high)
            if along(middle) < ratio:
                low = middle
            else:
                high = middle
        return self.surface(z, 0.5 * (low + high), upper, i)

    def middle(self, z, ratio):
        """Halfway between the surfaces at a share of the chord."""
        return tuple(0.5 * (p + q) for p, q in zip(self.on_chord(z, ratio, True),
                                                   self.on_chord(z, ratio, False)))

    def quarter(self, z):
        return self.placed(z, 0.0, 0.0)


class Plane:
    """Through the quarter chord at `z`, square to `normal`, and moved `by`
    along it; its y as near the root plane's as it can be."""

    def __init__(self, wing, z, normal=(0.0, 0.0, 1.0), by=0.0):
        self.through, self.normal = add(wing.quarter(z), normal, by), normal
        self.up = unit(add((0.0, 1.0, 0.0), normal, -normal[1]))
        self.along = cross(self.up, normal)
        self.origin = tuple(dot(self.through, normal) * n for n in normal)

    def flat(self, p):
        away = add(p, self.origin, -1.0)
        return (dot(away, self.along), dot(away, self.up))

    def solid(self, p):
        return add(add(self.origin, self.along, p[0]), self.up, p[1])


def outline(wing, plane, skin=(0.0, 0.0)):
    """The wing's section in a plane, less the skin, counter-clockwise."""
    level = abs(plane.normal[2]) == 1.0
    home = wing.panel(plane.through[2])

    def point(station, upper):
        depth = skin[0 if upper else 1]

        def on(z):
            p = wing.surface(z, station, upper, home)
            if depth == 0.0:
                return p
            # Square to the surface: from its two directions there.
            step = 1e-3 * station if station > 0.0 else 1e-9
            low, high = max(station - step, 0.0), min(station + step, 1.0)
            du = add(wing.surface(z, high, upper, home), wing.surface(z, low, upper, home), -1.0)
            dz = add(wing.surface(z + 0.01, station, upper, home),
                     wing.surface(z - 0.01, station, upper, home), -1.0)
            return add(p, unit(cross(dz, du)), -depth if upper else depth)

        def off(z):
            return dot(on(z), plane.normal) - dot(plane.through, plane.normal)

        z = plane.through[2]
        if not (level and depth == 0.0):
            a, b = z, z + 1.0
            fa, fb = off(a), off(b)
            for _ in range(40):
                if abs(fb) < 1e-11 or fa == fb:
                    break
                a, b, fa = b, b - fb * (b - a) / (fb - fa), fb
                fb = off(b)
            z = b
        return plane.flat(on(z))

    upper = [point(s, True) for s in PLACES]
    lower = [point(s, False) for s in PLACES]
    if skin != (0.0, 0.0):
        upper, lower = trimmed(upper, lower)
    return lower + upper[::-1]


def trimmed(upper, lower):
    """Two offset sides cut off where they meet in front of the tail."""
    def height(side, x):
        i = min(max(bisect.bisect_left(side, x, key=lambda p: p[0]), 1), len(side) - 1)
        (a, b), (c, d) = side[i - 1], side[i]
        return b + (d - b) * (x - a) / (c - a)

    end = min(upper[-1][0], lower[-1][0])
    if height(upper, end) > height(lower, end):
        return upper, lower
    low, high = 0.5 * end, end
    for _ in range(60):
        middle = 0.5 * (low + high)
        if height(upper, middle) > height(lower, middle):
            low = middle
        else:
            high = middle
    tail = (low, height(upper, low))
    return ([p for p in upper if p[0] < low] + [tail], [p for p in lower if p[0] < low] + [tail])


def moments(points):
    """Area and center of a counter-clockwise polygon."""
    area = x = y = 0.0
    for (a, b), (c, d) in zip(points, points[1:] + points[:1]):
        part = a * d - c * b
        area += part / 2
        x += (a + c) * part / 6
        y += (b + d) * part / 6
    return area, (x / area, y / area)


def length(points):
    return sum(math.dist(p, q) for p, q in zip(points, points[1:] + points[:1]))


def cut_off(points, axis, at, keep):
    """The part of a polygon on one side (`keep` 1: below) of a line."""
    out = []
    for p, q in zip(points, points[1:] + points[:1]):
        a, b = keep * (at - p[axis]), keep * (at - q[axis])
        if a >= 0:
            out.append(p)
        if (a > 0 > b) or (a < 0 < b):
            out.append(tuple(u + (v - u) * a / (a - b) for u, v in zip(p, q)))
    return out


def common(a, b):
    """What two convex counter-clockwise polygons have in common."""
    for (px, py), (qx, qy) in zip(b, b[1:] + b[:1]):
        side = [(qx - px) * (y - py) - (qy - py) * (x - px) for x, y in a]
        out = []
        for i, p in enumerate(a):
            j = (i + 1) % len(a)
            if side[i] >= 0:
                out.append(p)
            if side[i] * side[j] < 0:
                share = side[i] / (side[i] - side[j])
                out.append(tuple(u + (v - u) * share for u, v in zip(p, a[j])))
        a = out
    return a


def hull(points):
    # Points above each other but for a rounding: by their height; and those
    # in one place but for a rounding once.
    points = sorted({(round(x, 9), round(y, 9)) for x, y in points})
    halves = []
    for row in (points, points[::-1]):
        half = []
        for p in row:
            while len(half) > 1:
                (a, b), (c, d) = half[-2:]
                if (c - a) * (p[1] - b) - (d - b) * (p[0] - a) > 0:
                    break
                half.pop()
            half.append(p)
        halves.append(half[:-1])
    return halves[0] + halves[1]


class Member:
    """A straight spar from one place to another: round by its radius, or a
    bar by half its width and height."""

    def __init__(self, wing, start, end, half, rotation=0.0):
        self.start, self.end, self.half = start, end, half
        self.axis = unit(add(end, start, -1.0))
        self.length = math.dist(start, end)
        turn = [wing.placed(z, 1.0, 0.0) for z in (start[2], end[2])]
        chord = [add(p, wing.placed(z, 0.0, 0.0), -1.0) for p, z in zip(turn, (start[2], end[2]))]
        angle = sum(math.atan2(c[1], c[0]) for c in chord) / 2
        aft = (math.cos(angle), math.sin(angle), 0.0)
        self.aft = unit(add(aft, self.axis, -dot(aft, self.axis)))
        self.up = cross(self.axis, self.aft)
        # Positive: the front edge goes up.
        sin, cos = math.sin(math.radians(rotation)), math.cos(math.radians(rotation))
        self.aft, self.up = (
            add(tuple(cos * v for v in self.aft), self.up, -sin),
            add(tuple(cos * v for v in self.up), self.aft, sin))

    def rim(self, grown):
        if isinstance(self.half, float):
            r = self.half + grown
            return [add(tuple(r * math.cos(2 * math.pi * i / ROUND) * v for v in self.aft),
                        self.up, r * math.sin(2 * math.pi * i / ROUND)) for i in range(ROUND)]
        w, h = (v + grown for v in self.half)
        return [add(tuple(a * w * v for v in self.aft), self.up, b * h)
                for a, b in ((-1, 1), (1, 1), (1, -1), (-1, -1))]

    def cut(self, plane, by, grown):
        """The grown section in the rib's plane moved along its normal."""
        at = dot(plane.through, plane.normal) + by
        out = []
        for rim in self.rim(grown):
            p = add(self.start, rim)
            way = (at - dot(p, plane.normal)) / dot(self.axis, plane.normal)
            out.append(plane.flat(add(p, self.axis, way)))
        return out

    def seen(self, at, plane, grown):
        """The section in the level plane of an end, seen in the rib's."""
        out = []
        for rim in self.rim(grown):
            p = add(at, rim)
            out.append(plane.flat(add(p, self.axis, (at[2] - p[2]) / self.axis[2])))
        return out


def spar(wing, ratio, half, per_panel=True):
    """The members of a spar at a share of the chord, halfway up."""
    places = wing.z if per_panel else [wing.z[0], wing.z[-1]]
    points = [wing.middle(z, ratio) for z in places]
    return [Member(wing, a, b, half) for a, b in zip(points, points[1:])]


def opening(members, plane, thickness, clearance):
    """The hull of what a spar takes of a rib, seen along its normal: its
    sections in the rib's faces and, where two members meet in it, in the
    station between them."""
    half = 0.5 * thickness
    middle = dot(plane.through, plane.normal)

    def meets(m):
        ends = [dot(p, plane.normal) - middle for p in (m.start, m.end)]
        return ends[0] < half - 1e-6 and ends[1] > 1e-6 - half

    inside = [m for m in members if meets(m)]
    points = inside[0].cut(plane, -half, clearance) + inside[-1].cut(plane, half, clearance)
    for a, b in zip(inside, inside[1:]):
        points += a.seen(a.end, plane, clearance) + b.seen(b.start, plane, clearance)
    return hull(points)


def near(a, b):
    """The least distance from the points of `a` to the edges of `b`."""
    best = math.inf
    for (px, py), (qx, qy) in zip(b, b[1:] + b[:1]):
        dx, dy = qx - px, qy - py
        square = dx * dx + dy * dy
        if square == 0:
            continue
        for x, y in a:
            t = min(max(((x - px) * dx + (y - py) * dy) / square, 0.0), 1.0)
            best = min(best, math.hypot(px + t * dx - x, py + t * dy - y))
    return best


def rib(wing, plane, thickness, spars=(), skin=(0.0, 0.0), sheet=None):
    """Volume, center, each hole's outline and least material of a flat rib;
    `spars`: members and clearance of each; `sheet`: its outline, when it is
    not the wing's section."""
    sheet = sheet or outline(wing, plane, skin)
    area, center = moments(sheet)
    total, weight = area, [area * c for c in center]
    holes = []
    for members, clearance in spars:
        hole = opening(members, plane, thickness, clearance)
        size, middle = moments(hole)
        total -= size
        weight = [w - size * m for w, m in zip(weight, middle)]
        left = near(hole[::max(1, len(hole) // 90)], sheet)
        holes.append({"length": length(hole), "left": left, "area": size, "center": middle})
    return {"volume": total * thickness, "area": total,
            "center": plane.solid([w / total for w in weight]), "holes": holes}


def member_volume(member, bore=0.0):
    if isinstance(member.half, float):
        return math.pi * (member.half ** 2 - bore ** 2) * member.length
    return 4 * member.half[0] * member.half[1] * member.length


def even(wing, spacing):
    """The places of ribs no farther apart than that, by their keys."""
    places = [("root", 0.0)]
    for i, (a, b) in enumerate(zip(wing.z, wing.z[1:])):
        count = math.ceil((b - a) / spacing - 1e-6)
        places += [(f"p{i + 1}.{k}", a + (b - a) * k / count) for k in range(1, count)]
        places.append((f"p{i + 1}" if i + 1 < len(wing.panels) else "tip", b))
    return places


def example(root=300.0, spacing=100.0, tube=12.0, place=0.30, dihedral=0.0, tip="0012",
            thicknesses=None):
    """The ticket's structure: the ribs by key, and the spars' members."""
    wing = Wing([(root, "2412", 0.0), (240.0, "2412", 0.0), (150.0, tip, 0.0)],
                [(600.0, 0.0, 0.0), (400.0, 0.0, dihedral)])
    round_spar, bar = spar(wing, place, tube / 2), spar(wing, 0.65, (1.5, 3.0))
    ribs = {}
    for key, z in even(wing, spacing):
        thickness = (thicknesses or {"root": 3.0}).get(key, 2.0)
        z = min(max(z, thickness / 2), 1000.0 - thickness / 2)
        ribs[key] = dict(rib(wing, Plane(wing, z), thickness,
                             [(round_spar, 0.15), (bar, 0.1)]), z=z, thickness=thickness)
    return wing, ribs, round_spar, bar


def tell_ribs(ribs):
    for key, r in ribs.items():
        x, y, z = r["center"]
        holes = "  ".join(f"{h['length']:.4f} {h['left']:.3f}" for h in r["holes"])
        print(f"  {key:6} {r['z']:9.3f}  {r['volume']:12.3f}  "
              f"{x:.5f} {y:.5f} {z:.4f}  {holes}")


def tell_example(name, bore, **changes):
    _, ribs, tube, bar = example(**changes)
    print(f"case {name}: {len(ribs)} ribs, {sum(r['volume'] for r in ribs.values()):.2f} in all")
    tell_ribs(ribs)
    for what, members, inner in (("tube", tube, bore), ("bar", bar, 0.0)):
        for m in members:
            print(f"  {what} {member_volume(m, inner):.5f}, axis "
                  f"{[round(v, 6) for v in m.start]} to {[round(v, 6) for v in m.end]}")


def case_c():
    tell_example("C", 5.0)


# The edits of the ticket's case D. The rib at 300 mm, a 75th of the root's
# chord thick, was the third of six and is the fourth of eight.
CHANGED = {"root": 350.0, "spacing": 75.0, "tube": 14.0, "place": 0.28, "dihedral": 6.0,
           "tip": "0015"}


def case_d():
    tell_example("C with a rib of 4 mm", 5.0, thicknesses={"root": 3.0, "p1.3": 4.0})
    tell_example("D", 6.0, thicknesses={"root": 3.0, "p1.4": 350.0 / 75}, **CHANGED)


def conforming(wing, z, normal, thickness, skin):
    """A rib that follows the wing: its volume and its two faces' areas."""
    at = [i / 4 - 0.5 for i in range(5)]
    areas = [moments(outline(wing, Plane(wing, z, normal, thickness * s), skin))[0] for s in at]
    weights = (1, 4, 2, 4, 1)
    return sum(w * a for w, a in zip(weights, areas)) * thickness / 12, areas[0], areas[-1]


def leaning(degrees):
    """The normal of a rib turned from the root's plane."""
    return (-math.sin(math.radians(degrees)), 0.0, math.cos(math.radians(degrees)))


LEVEL = (0.0, 0.0, 1.0)

# A panel of 500 mm that is the same everywhere.
STRAIGHT = Wing([(200.0, "2412", 0.0), (200.0, "2412", 0.0)], [(500.0, 0.0, 0.0)])

# Three panels, each swept, tapered, twisted and raised by another amount.
SHAPED = Wing([(300.0, "2412", 2.0), (260.0, "2412", 1.0), (180.0, "2410", -1.0),
               (120.0, "0010", -3.0)],
              [(300.0, 5.0, 0.0), (300.0, 15.0, 4.0), (300.0, 25.0, 10.0)])
MIDDLES = (150.0, 450.0, 750.0)


def ribs_cases():
    """The ribs of geometry.wing_ribs by a name of their own."""
    out = {}
    root = Plane(STRAIGHT, 0.0)
    whole = outline(STRAIGHT, root)
    out["straight"] = rib(STRAIGHT, Plane(STRAIGHT, 90.0), 2.0)
    # From the leading edge to 60 % of the chord.
    out["part"] = rib(STRAIGHT, Plane(STRAIGHT, 270.0), 3.0,
                      sheet=cut_off(whole, 0, 0.35 * 200.0, 1))
    out["leaning"] = rib(STRAIGHT, Plane(STRAIGHT, 250.0, leaning(30.0)), 2.0)
    out["skin"] = rib(STRAIGHT, Plane(STRAIGHT, 250.0), 2.0, skin=(1.5, 1.0))
    out["loose"] = rib(STRAIGHT, Plane(STRAIGHT, 100.0), 2.0, skin=(2.0, 1.5))
    for i, z in enumerate((1.5, 150.0, 300.0, 450.0, 600.0, 750.0, 898.5)):
        out[f"shaped {i + 1}"] = rib(SHAPED, Plane(SHAPED, z), 3.0)
    for i, z in enumerate(MIDDLES):
        way = unit(add(SHAPED.quarter(300.0 * (i + 1)), SHAPED.quarter(300.0 * i), -1.0))
        out[f"square {i + 1}"] = dict(rib(SHAPED, Plane(SHAPED, z, way), 3.0), normal=way)
    for i, z in enumerate(MIDDLES):
        out[f"conforming {i + 1}"] = dict(zip(
            ("volume", "inner", "outer"), conforming(SHAPED, z, LEVEL, 20.0, (1.0, 1.0))))
    out["conforming, leaning"] = dict(zip(
        ("volume", "inner", "outer"),
        conforming(SHAPED, 450.0, leaning(10.0), 20.0, (1.0, 1.0))))
    return out


# A panel of 600 mm that is the same everywhere, and two that are swept,
# raised and tapered by different amounts, with one profile.
BEAM = Wing([(300.0, "2412", 0.0), (300.0, "2412", 0.0)], [(600.0, 0.0, 0.0)])
BENT = Wing([(300.0, "2412", 0.0), (240.0, "2412", 0.0), (180.0, "2412", 0.0)],
            [(400.0, 5.0, 2.0), (300.0, 20.0, 8.0)])


def at(side, x):
    """The height of an offset side over `x`."""
    i = min(max(bisect.bisect_left(side, x, key=lambda p: p[0]), 1), len(side) - 1)
    (a, b), (c, d) = side[i - 1], side[i]
    return b + (d - b) * (x - a) / (c - a)


def offset_sides(wing, skin):
    """The upper and the lower side of the root's section less the skin, to
    where they meet."""
    sheet = outline(wing, Plane(wing, 0.0), skin)
    count = max(range(len(sheet)), key=lambda i: sheet[i][0])
    return sheet[count + 1:][::-1], sheet[:count + 1]


def built_up(wing, ratio, width, deep, web, skin):
    """Two flat caps with their outer edges on the skin's inside and a web up
    to a cap's thickness from it: the polygons of the three sections."""
    x = (ratio - 0.25) * wing.chord(0.0)
    caps = []
    for side, inwards in zip(offset_sides(wing, (skin, skin)), (-1, 1)):
        # A chord of the curve, as long as the cap is wide, with its middle
        # over the place.
        half = 0.5 * width
        for _ in range(60):
            a, b = [(x + s * half, at(side, x + s * half)) for s in (-1, 1)]
            half *= width / math.dist(a, b)
        along = ((b[0] - a[0]) / width, (b[1] - a[1]) / width)
        into = (-inwards * along[1] * deep, inwards * along[0] * deep)
        four = [a, b, add(b, into), add(a, into)]
        caps.append(four if inwards > 0 else four[::-1])
    upper, lower = offset_sides(wing, (skin + deep, skin + deep))
    low, high = x - web / 2, x + web / 2
    caps.append([(low, at(lower, low)), (high, at(lower, high)),
                 (high, at(upper, high)), (low, at(upper, low))])
    return caps


def spars_cases():
    """The volumes and centers of geometry.wing_spars by a name."""
    out = {}
    sheet = outline(BEAM, Plane(BEAM, 0.0))
    tube = spar(BEAM, 0.30, 6.0)
    start = add(BEAM.middle(0.0, 0.60), (0.0, 1.0, 0.0))
    turned = [Member(BEAM, start, add(start, (0.0, 0.0, 600.0)), (2.0, 4.0), 10.0)]
    out["round and turned"] = rib(BEAM, Plane(BEAM, 200.0), 2.0, [(tube, 0.15), (turned, 0.1)])
    out["round and turned"]["at"] = start
    # A slot from the bar's lower side up and out, one down and out.
    slots = {}
    for name, ratio, way in (("above", 0.25, 1), ("below", 0.45, -1)):
        x, y, _ = BEAM.middle(0.0, ratio)
        for loose in (0.1, 0.5):
            part = cut_off(cut_off(sheet, 0, x + 2 + loose, 1), 0, x - 2 - loose, -1)
            part = cut_off(part, 1, y - way * (4 + loose), -way)
            slots[name, loose] = moments(part)[0]
    whole = moments(sheet)[0]
    out["slots"] = {"volume": 2 * (whole - slots["above", 0.1] - slots["below", 0.1])}
    out["one slot"] = {"volume": 2 * (whole - slots["below", 0.1])}
    out["a looser slot"] = {"volume": 2 * (whole - slots["above", 0.1] - slots["below", 0.5])}
    lean = Plane(BEAM, 300.0, leaning(25.0))
    out["leaning"] = rib(BEAM, lean, 4.0, [(tube, 0.15)])
    upper, lower, web = built_up(BEAM, 0.30, 10.0, 2.0, 1.5, 1.5)
    areas = [moments(p)[0] for p in (upper, lower, web)]
    shared = sum(abs(moments(common(web, cap))[0]) for cap in (upper, lower))
    out["upper cap"], out["lower cap"], out["web"] = ({"volume": 600 * a} for a in areas)
    out["joined"] = {"volume": 600 * (sum(areas) - shared)}
    single = spar(BENT, 0.30, 4.0, per_panel=False)
    each = spar(BENT, 0.55, 4.0)
    out["straight"] = {"volume": member_volume(single[0]), "axis": single[0].axis}
    out["following"] = {"volume": sum(member_volume(m) for m in each)}
    for i, m in enumerate(each):
        out[f"member {i + 1}"] = {"volume": member_volume(m), "axis": m.axis}
        square = Plane(BENT, (200.0, 550.0)[i], m.axis)
        out[f"square {i + 1}"] = rib(BENT, square, 2.0, [([m], 0.2)])
    return out


def tell(title, cases):
    print(title)
    for name, r in cases.items():
        values = [f"{key} " + (" ".join(f"{v:.6f}" for v in r[key])
                               if isinstance(r[key], tuple) else f"{r[key]:.3f}")
                  for key in ("volume", "area", "center", "normal", "inner", "outer", "axis", "at")
                  if key in r]
        print(f"  {name}: " + ", ".join(values))


CASES = {"C": case_c, "D": case_d, "ribs": lambda: tell("geometry.wing_ribs", ribs_cases()),
         "spars": lambda: tell("geometry.wing_spars", spars_cases())}


def main():
    for name in sys.argv[1:] or CASES:
        CASES[name]()


if __name__ == "__main__":
    main()
