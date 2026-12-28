#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Reference numbers of a wing of three panels and its tips (mitcad#7196).

    python3 -I tools/wing-sections-reference.py

Computes what core/wing's tests measure, independently of it: the airfoils'
points come from tools/airfoil-reference.py's formulas, each panel and each
wingtip from its definition in docs/wings.md point by point, without a spline.
Volumes are those of polygons: sections of many points added up along z, and
for the rounded and the beveled tip a closed mesh of many small faces. These
are computed values, not published ones.

The wing: Root, 300 mm, 2415, 2 degrees; 400 mm out 260 mm, 2412, 2; 750 mm
200 mm, 2410, 0; 1000 mm 150 mm, 0010, -2. Sweeps 0, 10, 25, dihedrals 2, 5
and 12 degrees, everything about the quarter chord.

Then the same with chords that go along arcs of ellipses ("arched"): the
Inner panel's along a whole one, the Middle one's linearly, the Outer one's
along the part from 20 to 90 % of one, with its sweep at 75 % of the chord.
"""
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

STATIONS = [(0.0, 300.0, "2415", 2.0), (400.0, 260.0, "2412", 2.0),
            (750.0, 200.0, "2410", 0.0), (1000.0, 150.0, "0010", -2.0)]
SWEEPS, DIHEDRALS = (0.0, 10.0, 25.0), (2.0, 5.0, 12.0)
COUNT = 1200
# Each panel's arc, None for a linear one, and where its sweep is measured.
LINEAR = [(None, 0.25)] * 3
ARCHED = [((0.0, 1.0), 0.25), (None, 0.25), ((0.2, 0.9), 0.75)]


def profile(code, places):
    """The upper and the lower points of a profile at these shares of x."""
    rows = [airfoil.surfaces(code, Decimal(x), "0.1015") for x in places]
    return [(float(r[0]), float(r[1])) for r in rows], [(float(r[2]), float(r[3])) for r in rows]


class Wing:
    def __init__(self, places, laws=LINEAR):
        self.laws = laws
        self.profiles = [profile(code, places) for _, _, code, _ in STATIONS]
        self.at = [(0.0, 0.0)]
        for i, (sweep, dihedral) in enumerate(zip(SWEEPS, DIHEDRALS)):
            span = STATIONS[i + 1][0] - STATIONS[i][0]
            x, y = self.at[-1]
            behind = (laws[i][1] - 0.25) * (STATIONS[i + 1][1] - STATIONS[i][1])
            self.at.append((x + span * math.tan(math.radians(sweep)) - behind,
                            y + span * math.tan(math.radians(dihedral))))

    def chord(self, z, panel):
        """Of an arc: the ellipse `c² = p + q t²` through both ends."""
        a, b = STATIONS[panel], STATIONS[panel + 1]
        s = (z - a[0]) / (b[0] - a[0])
        arc = self.laws[panel][0]
        if arc is None:
            return a[1] + s * (b[1] - a[1])
        q = (b[1] ** 2 - a[1] ** 2) / (arc[1] ** 2 - arc[0] ** 2)
        t = arc[0] + s * (arc[1] - arc[0])
        return math.sqrt(a[1] ** 2 - q * arc[0] ** 2 + q * t * t)

    def section(self, z, panel=None):
        """The upper and the lower points at z, of `panel` gone on there."""
        if panel is None:
            panel = next(i for i in range(3) if z <= STATIONS[i + 1][0])
        a, b = STATIONS[panel], STATIONS[panel + 1]
        s = (z - a[0]) / (b[0] - a[0])
        angle = math.radians(a[3] + s * (b[3] - a[3]))
        sin, cos = math.sin(angle), math.cos(angle)
        chord = self.chord(z, panel)
        # What each end's profile, on a chord of 1, counts for.
        arc, line = self.laws[panel]
        inner, outer = ((1 - s) * a[1], s * b[1]) if arc is None else ((1 - s) * chord, s * chord)
        x0, y0 = (p + s * (q - p) for p, q in zip(self.at[panel], self.at[panel + 1]))
        # The point at `line` goes straight between the stations.
        x0 += (line - 0.25) * (a[1] + s * (b[1] - a[1]) - chord)
        sides = []
        for p, q in zip(self.profiles[panel], self.profiles[panel + 1]):
            side = []
            for (px, py), (qx, qy) in zip(p, q):
                x = inner * px + outer * qx - 0.25 * chord
                y = inner * py + outer * qy
                side.append((x0 + x * cos + y * sin, y0 - x * sin + y * cos))
            sides.append(side)
        return sides


def area(sides):
    outline = sides[1] + sides[0][::-1]
    return 0.5 * sum(p[0] * q[1] - q[0] * p[1]
                     for p, q in zip(outline, outline[1:] + outline[:1]))


def simpson(f, a, b, n):
    h = (b - a) / n
    return h / 3 * sum((1 if i in (0, n) else 4 if i % 2 else 2) * f(a + i * h)
                       for i in range(n + 1))


def moved(sides, lines, by):
    return [[(p[0] + by * d[0], p[1] + by * d[1]) for p, d in zip(s, l)]
            for s, l in zip(sides, lines)]


def mesh_volume(rings):
    """Of a closed mesh between rings of as many points, each closed, the
    first and the last ring filled from their first point."""
    volume = 0.0

    def triangle(a, b, c):
        nonlocal volume
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2])
                   + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6

    n = len(rings[0])
    for r, s in zip(rings, rings[1:]):
        for i in range(n):
            j = (i + 1) % n
            triangle(r[i], r[j], s[j])
            triangle(r[i], s[j], s[i])
    for i in range(1, n - 1):
        triangle(rings[0][0], rings[0][i + 1], rings[0][i])
        triangle(rings[-1][0], rings[-1][i], rings[-1][i + 1])
    return volume


def tips(wing):
    chord = STATIONS[3][1]
    end = wing.section(1000.0)
    step = 0.01
    before, after = (wing.section(1000.0 + d, 2) for d in (-step, step))
    lines = [[((q[0] - p[0]) / (2 * step), (q[1] - p[1]) / (2 * step)) for p, q in zip(s, t)]
             for s, t in zip(before, after)]
    whole = area(end)
    half = [((u[0] - l[0]) / 2, (u[1] - l[1]) / 2) for u, l in zip(*end)]
    thickest = max(math.hypot(*h) for h in half)
    print(f"end area {whole:.4f}, half its greatest thickness {thickest:.6f}")
    for extension in (thickest, 20.0):
        # Rings from the upper surface over the end to the lower one, closed
        # across the station's plane: a strip for every pair of points.
        turns = 800
        rings = []
        for i in range(0, len(half), 4):
            (ux, uy), (lx, ly) = end[0][i], end[1][i]
            (dx, dy), (ex, ey) = lines[0][i], lines[1][i]
            depth = extension * math.hypot(*half[i]) / thickest
            ring = []
            for k in range(turns + 1):
                cos, sin = math.cos(math.pi * k / turns), math.sin(math.pi * k / turns)
                a, b = (1 + cos) / 2, (1 - cos) / 2
                r = depth * sin
                ring.append((a * ux + b * lx + r * (a * dx + b * ex),
                             a * uy + b * ly + r * (a * dy + b * ey), r))
            rings.append(ring)
        print(f"rounded, {extension:.6f} long: {abs(mesh_volume(rings)):.2f}")
    # A slice of the elliptical tip is the panel's section there, shrunk.
    long = 37.5
    volume = simpson(lambda t: area(moved(end, lines, long * math.sin(t)))
                     * math.cos(t) ** 3 * long, 0.0, math.pi / 2, 60)
    print(f"elliptical, {long} long: {volume:.2f}")
    print(f"pointed, 75 long: {whole * 75 / 3:.2f}")
    # Each line of the panel up to the plane that leans about the chord.
    angle, slope, long = math.radians(-2.0), math.tan(math.radians(30.0)), 15.0
    up = (math.sin(angle), math.cos(angle))
    qx, qy = wing.at[3]
    points = [(p, d) for s, l in zip(end, lines) for p, d in zip(s, l)]
    above = [slope * ((p[0] - qx) * up[0] + (p[1] - qy) * up[1]) for p, _ in points]
    rate = [1 - slope * (d[0] * up[0] + d[1] * up[1]) for _, d in points]
    rise = min(long * r - a for a, r in zip(above, rate))
    top = [(p[0] + d[0] * (rise + a) / r, p[1] + d[1] * (rise + a) / r, (rise + a) / r)
           for (p, d), a, r in zip(points, above, rate)]
    count = len(end[0])
    def ring(points):
        return points[count:] + points[count - 1::-1]
    print(f"beveled, {long} long at 30 degrees: "
          f"{mesh_volume([ring([(p[0], p[1], 0.0) for p, _ in points]), ring(top)]):.2f}")
    # Sections of one shape on the chord that the edges leave them.
    for extension, sweep, share, radii in ((37.5, 45.0, 0.5, (0.0, 0.0)),
                                           (37.5, 45.0, 0.5, (20.0, 10.0))):
        cos = math.cos(angle)
        lead = [-0.25 * chord * cos,
                extension * math.tan(math.radians(sweep)) - 0.25 * share * chord * cos]
        rear = [e + c * chord * cos for e, c in zip(lead, (1.0, share))]

        def edge(z, line, sign, radius):
            x = line[0] + (line[1] - line[0]) * z / extension
            if radius == 0.0:
                return x
            # The circle that touches the edge line and the end, by its
            # center's distance from both.
            length = math.hypot(line[1] - line[0], extension)
            center_z = extension - radius
            center = (line[0] + (line[1] - line[0]) * center_z / extension
                      + sign * radius * length / extension)
            touch = center_z + radius * sign * (line[1] - line[0]) / length
            if z < touch:
                return x
            return center - sign * math.sqrt(max(0.0, radius**2 - (z - center_z) ** 2))

        def slice_area(t):
            z = extension * (1 - t * t)
            wide = edge(z, rear, -1, radii[1]) - edge(z, lead, 1, radii[0])
            return whole * (wide / (chord * cos)) ** 2 * 2 * t * extension

        volume = simpson(slice_area, 0.0, 1.0, 20000)
        print(f"raked, {extension} long, corners {radii}: {volume:.2f}")


def report(laws, zs, slices):
    few = Wing(("0.05", "0.3", "0.7"), laws)
    for z in zs:
        print(f"z {z}: upper x, y, lower x, y at 5, 30 and 70 % of the mean line")
        upper, lower = few.section(z)
        for u, l in zip(upper, lower):
            print("  [" + ", ".join(f"{v:.6f}" for v in (*u, *l)) + "],")
    wing = Wing([(Decimal(i) / COUNT) ** 2 for i in range(COUNT + 1)], laws)
    for panel in range(3):
        a, b = STATIONS[panel][0], STATIONS[panel + 1][0]
        volume = simpson(lambda z: area(wing.section(z, panel)), a, b, slices)
        plan = simpson(lambda z: wing.chord(z, panel), a, b, 20000)
        print(f"panel {panel + 1}: {volume:.1f}, area from above {plan:.4f}")
    tips(wing)


def main():
    report(LINEAR, (0.0, 200.0, 400.0, 575.0, 750.0, 900.0, 1000.0), 2)
    print("arched:")
    report(ARCHED, (100.0, 300.0, 800.0, 900.0, 990.0), 40)


if __name__ == "__main__":
    main()
