#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Reference volumes of wings with each wingtip (mitcad#7196).

    python3 -I tools/wing-tips-reference.py

Computes what tools/cli/wing-tips-geometry-test.py measures with the real
kernel, independently of MitCad's code: the airfoils' points come from
tools/airfoil-reference.py's formulas, the panel and each wingtip from its
definition in docs/wings.md point by point, without a spline. Volumes are
those of polygons: sections of many points added up along z, and for the
rounded and the beveled tip a closed mesh of many small faces. These are
computed values, not published ones.

The panel: 100 mm of span, chords 150 and 120 mm, 10 degrees of sweep and 4
of dihedral, 1 degree of incidence at the root and -3 of twist, all about the
quarter chord; from 0012 to 0010 and from 2415 to 4412, each with the
standard and with a sharp trailing edge. Each line: the tip, how far it
reaches and the volume of the panel with it.
"""
import importlib.util
import math
import pathlib
import sys
from decimal import Decimal, getcontext

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent


def loaded(name, file):
    spec = importlib.util.spec_from_file_location(name, HERE / file)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


airfoil = loaded("airfoil", "airfoil-reference.py")
sections = loaded("sections", "wing-sections-reference.py")
area, simpson, moved = sections.area, sections.simpson, sections.moved
getcontext().prec = 25

SPAN, CHORDS = 100.0, (150.0, 120.0)
SWEEP, DIHEDRAL = math.radians(10.0), math.radians(4.0)
INCIDENCE, TWIST = 1.0, -3.0
LAST = {"standard": "0.1015", "sharp": "0.1036"}
COUNT = 1200

# The values of docs/wings.md's defaults on this station, and others.
DEFAULTS = [
    ("flat", {}), ("beveled", {"extension": 12.0, "rotation": 30.0}),
    ("rounded", {"extension": None}),
    ("elliptical", {"extension": 30.0}), ("pointed", {"extension": 60.0}),
    ("raked", {"extension": 30.0, "sweep": 45.0, "ratio": 0.5}),
]
OTHERS = [
    ("flat", {}), ("beveled", {"extension": 15.0, "rotation": -20.0}),
    ("rounded", {"extension": 14.0}),
    ("elliptical", {"extension": 40.0}), ("pointed", {"extension": 50.0}),
]
ROUND = ("raked", {"extension": 35.0, "sweep": 30.0, "ratio": 0.6, "radii": (10.0, 6.0)})
TURNED = ("raked", {"extension": 35.0, "sweep": 30.0, "ratio": 0.6, "rotation": -3.0})


class Panel:
    def __init__(self, codes, last):
        places = [(Decimal(i) / COUNT) ** 2 for i in range(COUNT + 1)]
        self.ends = []
        for code in codes:
            rows = [[float(v) for v in airfoil.surfaces(code, x, LAST[last])] for x in places]
            self.ends.append(([r[:2] for r in rows], [r[2:] for r in rows]))

    def section(self, z):
        """The upper and the lower points at z, also past the panel."""
        s = z / SPAN
        angle = math.radians(INCIDENCE + s * TWIST)
        sin, cos = math.sin(angle), math.cos(angle)
        chord = CHORDS[0] + s * (CHORDS[1] - CHORDS[0])
        x0, y0 = z * math.tan(SWEEP), z * math.tan(DIHEDRAL)
        sides = []
        for p, q in zip(*self.ends):
            side = []
            for (px, py), (qx, qy) in zip(p, q):
                x = (1 - s) * CHORDS[0] * px + s * CHORDS[1] * qx - 0.25 * chord
                y = (1 - s) * CHORDS[0] * py + s * CHORDS[1] * qy
                side.append((x0 + x * cos + y * sin, y0 - x * sin + y * cos))
            sides.append(side)
        return sides

    def volume(self):
        """The sections' area is a polynomial of the second degree."""
        return simpson(lambda z: area(self.section(z)), 0.0, SPAN, 2)


class End:
    """The last station and how the panel's lines go on there."""

    def __init__(self, panel):
        self.sides = panel.section(SPAN)
        self.area = area(self.sides)
        step = 0.01
        before, after = panel.section(SPAN - step), panel.section(SPAN + step)
        self.lines = [[((q[0] - p[0]) / (2 * step), (q[1] - p[1]) / (2 * step))
                       for p, q in zip(s, t)] for s, t in zip(before, after)]
        self.half = [((u[0] - l[0]) / 2, (u[1] - l[1]) / 2) for u, l in zip(*self.sides)]
        self.angle = math.radians(INCIDENCE + TWIST)
        self.quarter = (SPAN * math.tan(SWEEP), SPAN * math.tan(DIHEDRAL))

    def thickest(self):
        return max(math.hypot(*h) for h in self.half)

    def beveled(self, extension, rotation):
        """Each line of the panel up to a plane that leans about the chord."""
        slope = math.tan(math.radians(rotation))
        up = (math.sin(self.angle), math.cos(self.angle))
        points = [(p, d) for s, l in zip(self.sides, self.lines) for p, d in zip(s, l)]
        above = [slope * ((p[0] - self.quarter[0]) * up[0] + (p[1] - self.quarter[1]) * up[1])
                 for p, _ in points]
        rate = [1 - slope * (d[0] * up[0] + d[1] * up[1]) for _, d in points]
        rise = min(extension * r - a for a, r in zip(above, rate))
        far = [(rise + a) / r for a, r in zip(above, rate)]
        assert min(far) > 0.0
        count = len(self.sides[0])

        def ring(share):
            row = [(p[0] + d[0] * share * by, p[1] + d[1] * share * by, share * by)
                   for (p, d), by in zip(points, far)]
            return row[count:] + row[count - 1::-1]
        return sections.mesh_volume([ring(i / 8) for i in range(9)])

    def rounded(self, extension):
        """Half ellipses from the upper to the lower surface."""
        turns, thickest = 600, self.thickest()
        rings = []
        for i in range(0, len(self.half), 3):
            (ux, uy), (lx, ly) = self.sides[0][i], self.sides[1][i]
            (dx, dy), (ex, ey) = self.lines[0][i], self.lines[1][i]
            depth = extension * math.hypot(*self.half[i]) / thickest
            ring = []
            for k in range(turns + 1):
                cos, sin = math.cos(math.pi * k / turns), math.sin(math.pi * k / turns)
                a, b, r = (1 + cos) / 2, (1 - cos) / 2, depth * sin
                ring.append((a * ux + b * lx + r * (a * dx + b * ex),
                             a * uy + b * ly + r * (a * dy + b * ey), r))
            rings.append(ring)
        return abs(sections.mesh_volume(rings))

    def elliptical(self, extension):
        """A slice is the panel's section there, shrunk; where the end point
        is moves the slices and changes no area."""
        return simpson(lambda t: area(moved(self.sides, self.lines, extension * math.sin(t)))
                       * math.cos(t) ** 3 * extension, 0.0, math.pi / 2, 40)

    def pointed(self, extension):
        return self.area * extension / 3

    def raked(self, extension, sweep, ratio, rotation=0.0, radii=(0.0, 0.0)):
        """Sections of the station's shape on the chord between the straight
        lines of the two edges, less what the corners' arcs take of it."""
        chord = CHORDS[1]
        near = (chord * math.cos(self.angle), -chord * math.sin(self.angle))
        turned = self.angle + math.radians(rotation)
        far = (ratio * chord * math.cos(turned), -ratio * chord * math.sin(turned))
        # Along x from the station's quarter chord.
        lead = (-0.25 * near[0], extension * math.tan(math.radians(sweep)) - 0.25 * far[0])
        rear = (0.75 * near[0], lead[1] + far[0])

        def edge(z, line, sign, radius):
            x = line[0] + (line[1] - line[0]) * z / extension
            if radius == 0.0:
                return x
            # The circle that touches the edge's line and the end.
            length = math.hypot(line[1] - line[0], extension)
            center_z = extension - radius
            center = (line[0] + (line[1] - line[0]) * center_z / extension
                      + sign * radius * length / extension)
            touch = center_z + radius * sign * (line[1] - line[0]) / length
            if z < touch:
                return x
            return center - sign * math.sqrt(max(0.0, radius**2 - (z - center_z) ** 2))

        def slice_area(t):
            s = 1 - t * t
            whole = [a + s * (b - a) for a, b in zip(near, far)]
            left = edge(s * extension, rear, -1, radii[1]) - edge(s * extension, lead, 1, radii[0])
            size = math.hypot(*whole) / chord * left / whole[0]
            return self.area * size**2 * 2 * t * extension
        return simpson(slice_area, 0.0, 1.0, 20000)


def main():
    for codes, last, tips in (
            (("0012", "0010"), "standard", DEFAULTS), (("0012", "0010"), "sharp", DEFAULTS),
            (("2415", "4412"), "standard", [*OTHERS, ROUND]),
            (("2415", "4412"), "sharp", [*OTHERS, TURNED])):
        panel = Panel(codes, last)
        end, volume = End(panel), panel.volume()
        print(f"{codes[0]} to {codes[1]}, {last} trailing edge")
        for name, values in tips:
            values = dict(values)
            if name == "flat":
                print(f"  flat: 0, {volume:.2f}")
                continue
            if values["extension"] is None:
                values["extension"] = end.thickest()
            whole = volume + getattr(end, name)(**values)
            print(f"  {name} {values}: {values['extension']:.6f}, {whole:.2f}")


if __name__ == "__main__":
    main()
