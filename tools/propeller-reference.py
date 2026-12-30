#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The numbers of a propeller's blade (mitcad#7254) by a program that shares
no code with MitCad's: the definition's own equations evaluated point by
point, for the expected values of `features/propeller/tests.rs` and of
`tools/cli/propeller-test.py`, which imports it.

The equations are those of core/model-api/src/reference/solid-features.md
("Propeller"): the chord by the monotone cubic through the stations, the
section between two stations by 3 t^2 - 2 t^3, the twist by the pitch or by
the same cubic through the blade angles, the tips' closures, and the end of
the blade from the diameter its farthest point sweeps. The sections are the
exact ones (NACA four-digit, circles and ellipses), not fitted curves.

    python3 tools/propeller-reference.py

prints the example's values.
"""

import math

# The points of a surface's outline and the places the farthest point of a
# blade is looked for at; a caller may set fewer before its first blade.
POINTS = 400
PLACES = 400


def naca(camber, position, thickness, points=None):
    """The lower and the upper surface of a four-digit airfoil from the
    leading to the trailing edge, on a chord of 1."""
    points = points or POINTS
    sides = []
    for sign in (-1.0, 1.0):
        side = []
        for i in range(points + 1):
            s = i / points
            x = s * s
            half = 5 * thickness * (0.2969 * s - 0.1260 * x - 0.3516 * x ** 2
                                    + 0.2843 * x ** 3 - 0.1015 * x ** 4)
            if camber == 0:
                y, slope = 0.0, 0.0
            elif x < position:
                y = camber / position ** 2 * (2 * position * x - x * x)
                slope = 2 * camber / position ** 2 * (position - x)
            else:
                y = camber / (1 - position) ** 2 * (1 - 2 * position + 2 * position * x - x * x)
                slope = 2 * camber / (1 - position) ** 2 * (position - x)
            angle = math.atan(slope)
            side.append((x - sign * half * math.sin(angle), y + sign * half * math.cos(angle)))
        sides.append(side)
    return sides


def ellipse(thickness, closing=0.05, points=None):
    """The same of an ellipse whose surfaces end `closing` radians before
    its trailing end; the arc between them closes it."""
    points = points or POINTS
    sides = []
    for sign in (-1.0, 1.0):
        side = []
        for i in range(points + 1):
            angle = (math.pi - closing) * i / points
            side.append((0.5 * (1 - math.cos(angle)), sign * 0.5 * thickness * math.sin(angle)))
        sides.append(side)
    return sides


def ring(sides, axis, thickness=None):
    """The outline round once, about `axis` of its chord; an ellipse's of
    `thickness` with its closing arc."""
    lower, upper = sides
    arc = []
    if thickness is not None:
        for i in range(1, 20):
            angle = math.pi + 0.05 - 0.1 * i / 20
            arc.append((0.5 * (1 - math.cos(angle)), -0.5 * thickness * math.sin(angle)))
        # From the upper surface's end to the lower one's.
    points = lower[::-1] + upper[1:] + arc
    return [(x - axis, y) for x, y in points]


def area(points):
    n = len(points)
    return 0.5 * sum(points[i][0] * points[(i + 1) % n][1] - points[(i + 1) % n][0] * points[i][1]
                     for i in range(n))


def monotone(at, values):
    """The cubic through the values that keeps between neighbors (Fritsch
    and Butland's slopes), straight on beyond the ends."""
    n = len(at)
    step = [at[i + 1] - at[i] for i in range(n - 1)]
    rise = [(values[i + 1] - values[i]) / step[i] for i in range(n - 1)]
    slope = [0.0] * n
    for i in range(1, n - 1):
        a, b = rise[i - 1], rise[i]
        if a * b > 0:
            wa, wb = 2 * step[i] + step[i - 1], step[i] + 2 * step[i - 1]
            slope[i] = (wa + wb) / (wa / a + wb / b)

    def end(near, far, first, second):
        s = ((2 * near + far) * first - near * second) / (near + far)
        if s * first <= 0:
            return 0.0
        if first * second <= 0 and abs(s) > 3 * abs(first):
            return 3 * first
        return s

    if n == 2:
        slope = [rise[0]] * 2
    elif n > 2:
        slope[0] = end(step[0], step[1], rise[0], rise[1])
        slope[-1] = end(step[-1], step[-2], rise[-1], rise[-2])

    def law(x):
        if n == 1 or x <= at[0]:
            return values[0] + slope[0] * (x - at[0])
        if x >= at[-1]:
            return values[-1] + slope[-1] * (x - at[-1])
        i = max(k for k in range(n - 1) if at[k] <= x)
        t = (x - at[i]) / step[i]
        return ((2 * t ** 3 - 3 * t ** 2 + 1) * values[i] + (t ** 3 - 2 * t ** 2 + t) * step[i] * slope[i]
                + (3 * t ** 2 - 2 * t ** 3) * values[i + 1] + (t ** 3 - t ** 2) * step[i] * slope[i + 1])

    return law


def smooth(t):
    t = min(max(t, 0.0), 1.0)
    return t * t * (3 - 2 * t)


class Blade:
    """A blade of `stations`, each `(radius, size, ring, angle)`: the radius
    in mm, the chord or diameter, its outline (`ring`), and the blade angle in
    degrees or None (round, or with a pitch). `circles`: how many of them
    are round, from the first. `tip`: `(kind, length, reference, …)`, a raked
    one with its angle in degrees and its end chord's share."""

    def __init__(self, diameter, hub, stations, circles=0, pitch=None, tip=("flat",),
                 axis=0.25, transition=None):
        self.outer, self.hub = 0.5 * diameter, 0.5 * hub
        self.stations, self.circles, self.pitch = stations, circles, pitch
        self.tip, self.axis, self.transition = tip, axis, transition
        self.length = tip[1] if len(tip) > 1 else 0.0
        end = self.outer
        for _ in range(200):
            self.lay_out(end)
            reach = self.reach()
            if abs(reach - self.outer) < 1e-9:
                break
            end = math.sqrt(end * end + self.outer ** 2 - reach ** 2)
        self.end = end

    def lay_out(self, end):
        self.start = end - self.length
        self.at = [s[0] for s in self.stations]
        self.at[-1] = min(self.at[-1], self.start)
        sizes = [s[1] for s in self.stations]
        at, values = [0.0, *self.at], [sizes[0], *sizes]
        if self.start > self.at[-1]:
            at.append(self.start)
            values.append(sizes[-1])
        self.size = monotone(at, values)
        h = 1e-6
        self.tip_size = self.size(self.start)
        self.tip_slope = (self.tip_size - self.size(self.start - h)) / h
        if self.pitch is None:
            turned = [(a, math.radians(s[3])) for a, s in zip([s[0] for s in self.stations],
                                                             self.stations) if s[3] is not None]
            self.angles = monotone([a for a, _ in turned], [b for _, b in turned])
        else:
            self.angles = lambda r: math.atan2(self.pitch, 2 * math.pi * r)

    def angle(self, r):
        """The blade angle at the radius `r`, radians."""
        if 0 < self.circles < len(self.stations):
            circle, station = self.stations[self.circles - 1][0], self.stations[self.circles][0]
            if r < station:
                h = 1e-5
                slope = (self.angles(station + h) - self.angles(station)) / h
                over, way = station - circle, max(r - circle, 0.0)
                return self.angles(station) - 0.5 * slope * over + 0.5 * slope * way * way / over
        return self.angles(r)

    def chord(self, r):
        """The chord between the hub and the tip's start."""
        value = self.size(r)
        if self.transition:
            length, growth = self.transition
            value *= growth + (1 - growth) * smooth((r - self.hub) / length)
        return value

    def outline(self, r):
        """The outline on a chord of 1 there."""
        at = self.at
        if r <= at[0]:
            return self.stations[0][2]
        if r >= at[-1]:
            return self.stations[-1][2]
        i = max(k for k in range(len(at) - 1) if at[k] <= r)
        share = smooth((r - at[i]) / (at[i + 1] - at[i]))
        return [(a[0] + share * (b[0] - a[0]), a[1] + share * (b[1] - a[1]))
                for a, b in zip(resampled(self.stations[i][2]), resampled(self.stations[i + 1][2]))]

    def section(self, r):
        """The points round the section at `r` as (x, y): x away from the way
        the blade moves, y the way it pulls."""
        left, back = 1.0, 0.0
        size = self.chord(r) if r <= self.start else None
        reference = 0.0
        if size is None:
            way = (r - self.start) / self.length
            trend = self.tip_slope / self.tip_size * self.length
            size = self.tip_size * math.exp(trend * (way - 0.5 * way * way))
            kind = self.tip[0]
            reference = self.tip[2] - self.axis
            across = math.sqrt(max(1 - way * way, 0.0))
            if kind == "elliptical":
                left = across
            elif kind == "rounded":
                left = 1 - 2 * self.length / self.tip_size * (1 - across)
            elif kind == "pointed":
                left = 1 - way * way
            elif kind == "raked":
                left = 1 - (1 - self.tip[4]) * way * way
                back = 0.5 * math.tan(math.radians(self.tip[3])) * self.length * way * way
        angle = self.angle(r)
        cos, sin = math.cos(angle), math.sin(angle)
        points = []
        for a, b in self.outline(r):
            along = size * (a * left + reference * (1 - left)) + back
            across = size * b * left
            points.append((cos * along + sin * across, cos * across - sin * along))
        return points

    def reach(self):
        far = 0.0
        for i in range(PLACES + 1):
            r = self.hub + (self.start - self.hub) * i / PLACES
            far = max(far, math.hypot(r, max(abs(x) for x, _ in self.section(r))))
        if self.length:
            for i in range(1, PLACES + 1):
                r = self.start + self.length * math.sin(0.5 * math.pi * i / PLACES)
                far = max(far, math.hypot(r, max(abs(x) for x, _ in self.section(r))))
        return far

    def section_area(self, r):
        return abs(area(self.section(r)))

    def volume(self, start, pieces=2000):
        """From the plane at `start` to the end of the tip."""
        def part(low, high, place):
            total = 0.0
            for i in range(pieces):
                a, b = low + (high - low) * i / pieces, low + (high - low) * (i + 1) / pieces
                m = 0.5 * (a + b)
                total += self.section_area(place(m)) * (place(b) - place(a))
            return total
        whole = part(start, self.start, lambda v: v)
        if self.length:
            whole += part(0.0, 0.5 * math.pi, lambda v: self.start + self.length * math.sin(v))
        return whole


def resampled(points):
    """The same places of every outline: lower side, upper side, and the arc
    or the straight line that closes it."""
    sides = 2 * POINTS + 1
    closing = points[sides:]
    if closing:
        return points
    a, b = points[sides - 1], points[0]
    return points + [(a[0] + (b[0] - a[0]) * i / 20, a[1] + (b[1] - a[1]) * i / 20)
                     for i in range(1, 20)]


def widest(points):
    """The farthest two points of a section: their distance and the angle of
    the line from the front one to the back one to the plane of rotation,
    degrees, the front one ahead."""
    # On the hull only, which is quicker.
    ordered = sorted(set(points))

    def half(points):
        chain = []
        for p in points:
            while len(chain) > 1 and ((chain[-1][0] - chain[-2][0]) * (p[1] - chain[-2][1])
                                      - (chain[-1][1] - chain[-2][1]) * (p[0] - chain[-2][0])) <= 0:
                chain.pop()
            chain.append(p)
        return chain[:-1]

    hull = half(ordered) + half(ordered[::-1])
    far, a, b = max((math.dist(p, q), p, q) for i, p in enumerate(hull) for q in hull[i:])
    if a[0] > b[0]:
        a, b = b, a
    return far, math.degrees(math.atan2(a[1] - b[1], b[0] - a[0]))


def leaning(edges):
    """How a section lies, from its outline's edges `(from, to)` all one way
    round, in any order: the angle of the axis it is longest about, as
    `widest` has it, and how many times longer than thick it is about its two
    axes. By the second moments of its area, which follow every point a
    little: `widest`'s line hangs on the two ends alone, and round a blunt end
    the distance hardly changes (60 mm out on the example, 0.32 degrees make
    the longest line 0.0004 mm shorter)."""
    whole = sx = sy = xx = yy = xy = 0.0
    for (x0, y0), (x1, y1) in edges:
        k = x0 * y1 - x1 * y0
        whole += k / 2
        sx += k * (x0 + x1) / 6
        sy += k * (y0 + y1) / 6
        xx += k * (x0 * x0 + x0 * x1 + x1 * x1) / 12
        yy += k * (y0 * y0 + y0 * y1 + y1 * y1) / 12
        xy += k * (x0 * y1 + 2 * x0 * y0 + 2 * x1 * y1 + x1 * y0) / 24
    sx, sy = sx / whole, sy / whole
    xx, yy, xy = xx / whole - sx * sx, yy / whole - sy * sy, xy / whole - sx * sy
    long = 0.5 * (xx + yy) + math.hypot(0.5 * (xx - yy), xy)
    return (-math.degrees(0.5 * math.atan2(2 * xy, xx - yy)),
            math.sqrt(long / (xx + yy - long)))


def example(**changes):
    """The example of the reference and the user guide."""
    airfoil = ring(naca(0.04, 0.4, 0.12), 0.25)
    circle = ring(ellipse(1.0), 0.5, 1.0)
    oval = ring(ellipse(0.55), 0.5, 0.55)
    values = {
        "diameter": 300.0, "hub": 40.0, "circles": 2, "pitch": 150.0,
        "tip": ("elliptical", 12.0, 0.5),
        "stations": [(22.0, 14.0, circle, None), (30.0, 14.0, circle, None),
                     (42.0, 20.0, oval, None), (75.0, 34.0, airfoil, None),
                     (135.0, 18.0, airfoil, None)],
    }
    values.update(changes)
    return Blade(**values)


def main():
    blade = example()
    print(f"the tip starts at {blade.start:.6f} mm, the blade's axis ends at {blade.end:.6f} mm")
    for r in (22, 30, 36, 42, 60, 75, 100, 120, 135):
        far, line = widest(blade.section(r))
        print(f"r {r:5.1f}: chord {blade.chord(r):.6f}, angle "
              f"{math.degrees(blade.angle(r)):.6f}, area {blade.section_area(r):.5f}, "
              f"farthest points {far:.4f} at {line:.4f}")
    print(f"volume beyond r = 20: {blade.volume(20.0):.3f}")


if __name__ == "__main__":
    main()
