# SPDX-License-Identifier: MIT
"""What a wing measures, worked out for the wing tests without MitCad's code
(mitcad#7196), and the scripts that ask the program for the same.

The airfoils' points come from tools/airfoil-reference.py's formulas, the
panels, the chord distributions, the wingtips and the alignment lines from
their definitions in docs/wings.md, point by point and without a spline. A
section is a polygon of 1801 points on each surface, closer together at the
nose: its area is within 1e-6 of the curves' (POINTS). An area of a panel is
a polynomial along the span, so that Simpson's rule gives its volume; the
rounded and the beveled tip are closed meshes of many small faces.

Lengths are mm, angles degrees; x runs aft from the root's quarter chord, y
up, z outwards along the span, as in docs/wings.md.
"""

import functools
import importlib.util
import json
import math
import os
import re
import sys
import traceback
from decimal import Decimal, getcontext

import reported_designs
from reported_designs import check, load, timed_run

HERE = os.path.dirname(os.path.abspath(__file__))
POINTS = 1800
# A volume's share it may differ by, as geometry.wing_tips has it: the
# airfoils are drawn within 0.000 002 of the chord of their formulas.
VOLUME = 1e-4
# mm between the program's curve and the formulas' points on it.
ON_CURVE = 0.002


@functools.lru_cache(maxsize=None)
def _formulas():
    path = os.path.join(os.path.dirname(HERE), "airfoil-reference.py")
    spec = importlib.util.spec_from_file_location("airfoil_reference", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    getcontext().prec = 20
    return module


@functools.lru_cache(maxsize=None)
def profile(code, count=POINTS, last="0.1015"):
    """The upper and the lower points of a four-digit airfoil on a chord of 1,
    from the leading to the trailing edge; `last` 0.1036 is sharp."""
    rows = [_formulas().surfaces(code, (Decimal(i) / count) ** 2, last) for i in range(count + 1)]
    return ([(float(r[0]), float(r[1])) for r in rows], [(float(r[2]), float(r[3])) for r in rows])


def naca(code):
    """The same airfoil as a definition has it."""
    return {"type": "naca_four_digit", "camber_ratio": int(code[0]) / 100,
            "camber_position_ratio": int(code[1]) / 10, "thickness_ratio": int(code[2:]) / 100}


def coordinates(name, code, count=60):
    """An airfoil's coordinate file, from the trailing edge over the upper
    surface to the leading edge and back below."""
    upper, lower = profile(code, count)
    lines = [f"{x:.7f} {y:.7f}" for x, y in upper[::-1] + lower[1:]]
    return "\n".join([name, *lines, ""])


def moments(points):
    """A polygon's signed area and its first moments."""
    area = x = y = 0.0
    for (a, b), (c, d) in zip(points, points[1:] + points[:1]):
        part = a * d - c * b
        area += part / 2
        x += (a + c) * part / 6
        y += (b + d) * part / 6
    return area, x, y


def half_plane(points, through, normal):
    """The part of a polygon on the side of a line its normal points to."""
    sides = [(p[0] - through[0]) * normal[0] + (p[1] - through[1]) * normal[1] for p in points]
    out = []
    for i, p in enumerate(points):
        j = (i + 1) % len(points)
        if sides[i] >= 0:
            out.append(p)
        if (sides[i] > 0 > sides[j]) or (sides[i] < 0 < sides[j]):
            share = sides[i] / (sides[i] - sides[j])
            out.append(tuple(u + share * (v - u) for u, v in zip(p, points[j])))
    return out


def simpson(f, a, b, n):
    h = (b - a) / n
    return h / 3 * sum((1 if i in (0, n) else 4 if i % 2 else 2) * f(a + i * h)
                       for i in range(n + 1))


def askew(radius, axis, thickness):
    """The area that a round member needs of a flat rib square to z: its
    ellipses in the two faces and what lies between them."""
    lean = math.hypot(axis[0], axis[1]) / abs(axis[2])
    return math.pi * radius ** 2 / abs(axis[2]) + 2 * radius * thickness * lean


class Station:
    def __init__(self, chord, code, incidence=0.0):
        self.chord, self.code, self.incidence = chord, code, incidence


class Panel:
    """`arc` None: the chord goes evenly; else where on the ellipse's arc the
    inner and the outer end are (docs/wings.md, "Chord distribution"). The
    sweep is that of the line at `at` of the chord."""

    def __init__(self, span, sweep=0.0, dihedral=0.0, arc=None, at=0.25):
        self.span, self.sweep, self.dihedral, self.arc, self.at = span, sweep, dihedral, arc, at


NARROWS, WIDENS = (0.0, 1.0), (1.0, 0.0)


class Wing:
    """One half, every station turned about its quarter chord."""

    def __init__(self, stations, panels, count=POINTS):
        self.stations, self.panels, self.count = stations, panels, count
        self.z, self.quarters = [0.0], [(0.0, 0.0)]
        for i, p in enumerate(panels):
            # The straight line is the one at `at`, not the quarter chord's.
            x, y = self.quarters[-1]
            bend = (p.at - 0.25) * (stations[i].chord - stations[i + 1].chord)
            self.quarters.append((x + bend + p.span * math.tan(math.radians(p.sweep)),
                                  y + p.span * math.tan(math.radians(p.dihedral))))
            self.z.append(self.z[-1] + p.span)

    @property
    def half_span(self):
        return self.z[-1]

    def where(self, z, panel=None):
        """The panel, the inner one at a station, and the share of its span."""
        if panel is None:
            panel = next((i for i in range(len(self.panels)) if z <= self.z[i + 1]), len(self.panels) - 1)
        return panel, (z - self.z[panel]) / self.panels[panel].span

    def chord(self, z, panel=None):
        i, s = self.where(z, panel)
        a, b = self.stations[i].chord, self.stations[i + 1].chord
        arc = self.panels[i].arc
        if arc is None or a == b:
            return a + s * (b - a)
        first, last = arc
        t = first + s * (last - first)
        return math.sqrt(a * a + (t * t - first * first) / (last * last - first * first) * (b * b - a * a))

    def angle(self, z, panel=None):
        i, s = self.where(z, panel)
        a, b = self.stations[i].incidence, self.stations[i + 1].incidence
        return a + s * (b - a)

    def quarter(self, z, panel=None):
        i, s = self.where(z, panel)
        p, a = self.panels[i], self.stations[i].chord
        x0, y0 = self.quarters[i]
        reach = s * p.span
        return (x0 + reach * math.tan(math.radians(p.sweep)) + (p.at - 0.25) * (a - self.chord(z, i)),
                y0 + reach * math.tan(math.radians(p.dihedral)))

    def placed(self, z, x, y, panel=None):
        """A point `x` behind the quarter chord and `y` above the chord."""
        angle, (x0, y0) = math.radians(self.angle(z, panel)), self.quarter(z, panel)
        return (x0 + x * math.cos(angle) + y * math.sin(angle),
                y0 - x * math.sin(angle) + y * math.cos(angle))

    def on_chord(self, z, ratio, panel=None):
        return self.placed(z, (ratio - 0.25) * self.chord(z, panel), 0.0, panel)

    def shape(self, z, panel=None, pick=None):
        """The two surfaces' points on the chord line's own axes. On an even
        chord the blend of the two ends at their sizes, on an arc the blend
        of the two shapes on a chord of 1."""
        i, s = self.where(z, panel)
        a, b = self.stations[i], self.stations[i + 1]
        chord = self.chord(z, i)
        if self.panels[i].arc is None:
            u, v = (1 - s) * a.chord, s * b.chord
        else:
            u, v = (1 - s) * chord, s * chord
        sides = []
        for p, q in zip(profile(a.code, self.count), profile(b.code, self.count)):
            pairs = zip(p, q) if pick is None else ((p[k], q[k]) for k in pick)
            sides.append([(u * px + v * qx - 0.25 * chord, u * py + v * qy) for (px, py), (qx, qy) in pairs])
        return sides

    def section(self, z, panel=None, pick=None):
        return [[self.placed(z, x, y, panel) for x, y in side] for side in self.shape(z, panel, pick)]

    def outline(self, z, panel=None):
        """The whole section, counter-clockwise."""
        upper, lower = self.section(z, panel)
        return lower + upper[::-1]

    def heights(self, z, ratio):
        """The upper and the lower surface over a share of the chord, where
        the chord lies along x."""
        assert self.angle(z) == 0.0
        x, found = self.on_chord(z, ratio)[0], []
        for side in self.section(z):
            i = next(i for i, p in enumerate(side) if p[0] >= x and i > POINTS // 10)
            (a, b), (c, d) = side[i - 1], side[i]
            found.append(b + (d - b) * (x - a) / (c - a))
        return found

    def middle(self, z, ratio):
        """Halfway between the surfaces over a share of the chord."""
        return (self.on_chord(z, ratio)[0], sum(self.heights(z, ratio)) / 2, z)

    def area(self, z, panel=None):
        upper, lower = self.shape(z, panel)
        return moments(lower + upper[::-1])[0]

    def panel_volume(self, i):
        """The blend's area on a chord of 1 is of the second degree along the
        span, and so is the square of an arc's chord."""
        a, b = self.z[i], self.z[i + 1]
        if self.panels[i].arc is None:
            return simpson(lambda z: self.area(z, i), a, b, 2)
        ends = [a, (a + b) / 2, b]
        f = [self.area(z, i) / self.chord(z, i) ** 2 for z in ends]

        def area(z):
            s = (z - a) / (b - a)
            shape = f[0] + s * (4 * f[1] - 3 * f[0] - f[2]) + s * s * 2 * (f[0] + f[2] - 2 * f[1])
            return shape * self.chord(z, i) ** 2
        return simpson(area, a, b, 40)

    def volume(self):
        return sum(self.panel_volume(i) for i in range(len(self.panels)))

    def center(self):
        """Of a half's mass: the sections' first moments along the span."""
        total = [0.0] * 4
        for i, _ in enumerate(self.panels):
            for k in range(4):
                def part(z, i=i, k=k):
                    upper, lower = _coarse(self, 300).section(z, i)
                    area, x, y = moments(lower + upper[::-1])
                    return (area, x, y, area * z)[k]
                total[k] += simpson(part, self.z[i], self.z[i + 1], 24)
        return [v / total[0] for v in total[1:]]

    def planform(self):
        """The area of one half seen from above, the chords along the span."""
        return sum(simpson(lambda z, i=i: self.chord(z, i), self.z[i], self.z[i + 1], 200)
                   for i in range(len(self.panels)))

    # ---- past the last station ----

    def lines(self):
        """The last station's points and how the last panel's own lines go on
        there, mm for each mm outwards."""
        end, step, last = self.half_span, 0.01, len(self.panels) - 1
        before, after = self.section(end - step, last), self.section(end + step, last)
        return self.section(end), [[tuple((v - u) / (2 * step) for u, v in zip(p, q)) for p, q in zip(s, t)]
                                   for s, t in zip(before, after)]

    def aligned(self, ratio):
        """The line a share of the chord goes on along, seen from above: its x
        at the last station and how far aft it goes for each mm outwards."""
        end, step, last = self.half_span, 0.001, len(self.panels) - 1
        before, after = (self.on_chord(end + d, ratio, last)[0] for d in (-step, step))
        return self.on_chord(end, ratio)[0], (after - before) / (2 * step)

    def tip_volume(self, tip):
        """Of a wingtip as a definition has it, by its type's definition in
        docs/wings.md. Where an end point lies moves the slices and changes
        no area."""
        chord, kind = self.stations[-1].chord, tip["type"]
        if kind == "flat":
            return 0.0
        long = tip.get("extension")
        whole = self.area(self.half_span)
        if kind == "pointed":
            return whole * (0.5 * chord if long is None else long) / 3
        if kind == "raked":
            assert "rotation_angle" not in tip and "leading_edge_radius" not in tip
            long, share = 0.25 * chord if long is None else long, tip.get("chord_ratio", 0.5)
            return whole * long / 3 * (1 + share + share * share)
        (upper, lower), (up, low) = self.lines()
        if kind == "elliptical":
            long = 0.25 * chord if long is None else long

            def slice_area(z):
                sides = [[(p[0] + z * d[0], p[1] + z * d[1]) for p, d in zip(s, l)]
                         for s, l in ((upper, up), (lower, low))]
                return moments(sides[1] + sides[0][::-1])[0]
            # Of the second degree in z, times 1 - (z / long)^2.
            a, m, b = (slice_area(z) for z in (0.0, long / 2, long))
            first, second = 4 * m - 3 * a - b, 2 * (a + b - 2 * m)
            return long * (a * 2 / 3 + first / 4 + second * 2 / 15)
        if kind == "rounded":
            return self._rounded(long, upper, lower, up, low)
        assert kind == "beveled"
        return self._beveled(0.1 * chord if long is None else long, tip.get("rotation_angle", 30.0),
                             upper + lower[::-1], up + low[::-1])

    def _rounded(self, long, upper, lower, up, low):
        """Half ellipses from the upper to the lower surface, each as many
        times deeper than half its height as at the thickest place."""
        half = [math.dist(u, l) / 2 for u, l in zip(upper, lower)]
        long = max(half) if long is None else long
        rings, turns = [], 240
        for i in range(0, len(half), max(1, len(half) // 300)):
            ring = []
            for k in range(turns + 1):
                a = (1 + math.cos(math.pi * k / turns)) / 2
                r = long * half[i] / max(half) * math.sin(math.pi * k / turns)
                ring.append(tuple(a * (upper[i][j] + r * up[i][j]) + (1 - a) * (lower[i][j] + r * low[i][j])
                                  for j in range(2)) + (r,))
            rings.append(ring)
        return abs(_mesh_volume(rings))

    def _beveled(self, long, turned, points, lines):
        """Every line of the panel up to a plane that leans about the chord."""
        slope = math.tan(math.radians(turned))
        angle = math.radians(self.stations[-1].incidence)
        up, at = (math.sin(angle), math.cos(angle)), self.quarters[-1]
        above = [slope * ((p[0] - at[0]) * up[0] + (p[1] - at[1]) * up[1]) for p in points]
        rate = [1 - slope * (d[0] * up[0] + d[1] * up[1]) for d in lines]
        rise = min(long * r - a for a, r in zip(above, rate))
        far = [(rise + a) / r for a, r in zip(above, rate)]
        assert min(far) > 0.0
        rings = [[(p[0] + d[0] * h * k / 8, p[1] + d[1] * h * k / 8, h * k / 8)
                  for p, d, h in zip(points, lines, far)] for k in range(9)]
        return abs(_mesh_volume(rings))

    def reach(self, tip):
        """How far a wingtip goes past the panels."""
        chord = self.stations[-1].chord
        if tip["type"] == "flat":
            return 0.0
        if tip.get("extension") is not None:
            return tip["extension"]
        if tip["type"] == "rounded":
            upper, lower = self.section(self.half_span)
            return max(math.dist(u, l) for u, l in zip(upper, lower)) / 2
        return {"beveled": 0.1, "elliptical": 0.25, "raked": 0.25, "pointed": 0.5}[tip["type"]] * chord


@functools.lru_cache(maxsize=None)
def _coarse(wing, count):
    return Wing(wing.stations, wing.panels, count)


def _mesh_volume(rings):
    """Of a closed mesh between rings of as many points, each closed, the
    first and the last one filled from their first point."""
    volume = 0.0

    def triangle(a, b, c):
        nonlocal volume
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2])
                   + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6
    n = len(rings[0])
    # Near the origin the triangles' own rounding stays small.
    base = rings[0][0]
    rings = [[tuple(u - v for u, v in zip(p, base)) for p in ring] for ring in rings]
    for r, s in zip(rings, rings[1:]):
        for i in range(n):
            j = (i + 1) % n
            triangle(r[i], r[j], s[j])
            triangle(r[i], s[j], s[i])
    for i in range(1, n - 1):
        triangle(rings[0][0], rings[0][i + 1], rings[0][i])
        triangle(rings[-1][0], rings[-1][i], rings[-1][i + 1])
    return volume


# ---- the ticket's reference wing ----

REFERENCE = ([(300.0, "2415", 2.0), (260.0, "2412", 2.0), (200.0, "2410", 0.0), (150.0, "0010", -2.0)],
             [(400.0, 0.0, 2.0), (350.0, 10.0, 5.0), (250.0, 25.0, 12.0)])


def reference_wing(arc=None, **outer):
    """Three panels of 400, 350 and 250 mm, the outermost's chord along `arc`;
    `outer` changes its `sweep`, `dihedral`, `chord` or `code`."""
    stations, panels = [list(s) for s in REFERENCE[0]], [list(p) for p in REFERENCE[1]]
    stations[3][0], stations[3][1] = outer.get("chord", 150.0), outer.get("code", "0010")
    panels[2][1], panels[2][2] = outer.get("sweep", 25.0), outer.get("dihedral", 12.0)
    return Wing([Station(*s) for s in stations],
                [Panel(*p, arc=arc if i == 2 else None) for i, p in enumerate(panels)])


def reference_definition(**fields):
    """The same as `add_feature` takes it. The values that the tests change
    have names."""
    made = {"type": "wing", "plane": "xy", "root_chord": "RootChord = 300 mm", "incidence_angle": "2 deg",
            "root_profile": naca("2415"), "root_name": "Root",
            "sections": [
                {"id": "p1", "name": "Inner", "station_name": "Station 1", "span": "400 mm",
                 "dihedral_angle": "2 deg", "chord": "Chord1 = 260 mm", "incidence_angle": "2 deg",
                 "profile": naca("2412")},
                {"id": "p2", "name": "Middle", "station_name": "Station 2", "span": "350 mm",
                 "sweep_angle": "10 deg", "dihedral_angle": "5 deg", "chord": "Chord2 = 200 mm",
                 "incidence_angle": "0 deg", "profile": naca("2410")},
                {"id": "p3", "name": "Outer", "station_name": "Tip", "span": "250 mm",
                 "sweep_angle": "OuterSweep = 25 deg", "dihedral_angle": "12 deg",
                 "chord": "TipChord = 150 mm", "incidence_angle": "-2 deg", "profile": naca("0010")}],
            "operation": "new_body"}
    made.update(fields)
    return made


def again(definition, **fields):
    """The same with its parameters as they are in the design by now: `Span =
    20 mm` gave the name, `Span` uses it."""
    return {**json.loads(re.sub(r'"(\w+) = [^"]*"', r'"\1"', json.dumps(definition))), **fields}


# ---- the program ----

class Steps:
    """A script of mitcad-cli run whose answers are looked up by name."""

    def __init__(self):
        self.steps, self.names, self.states = [], {}, []

    def cmd(self, name, /, **fields):
        self.steps.append({"cmd": name, **fields})

    def told(self, key, name, /, **fields):
        self.names[key] = len(self.steps)
        self.cmd(name, **fields)

    def add(self, definition):
        self.cmd("add_feature", **{"def": definition})

    def edit(self, uid, definition):
        self.cmd("edit_feature", uid=uid, **{"def": definition})

    def undo(self, times=1):
        for _ in range(times):
            self.cmd("undo")

    def query(self, key, name, /, **fields):
        self.names[key] = len(self.steps)
        self.steps.append({"query": {"query": name, **fields}})

    def expect(self, **fields):
        self.steps.append({"expect": fields})

    def good(self, uid):
        """The feature is there without a warning; one that is not is told
        when the script has run to its end."""
        self.states.append((len(self.steps), uid))
        self.steps.append({"query": {"query": "timeline"}})

    def volume(self, body, volume, tolerance=VOLUME, **fields):
        self.expect(body=body, volume=round(volume, 4), tolerance=tolerance, **fields)

    def sound(self, key, bodies):
        """Asks what `check_sound` reads."""
        self.query(key, "check_geometry", bodies=bodies, intersections=True)

    def section(self, wing, uid, body, z, next_feature, panel=None, side=1, within=ON_CURVE, end=False):
        """The body cut off at `z` ends in the wing's section there: both of
        its curves go through points of the formulas, from the leading to
        the trailing edge. `next_feature` is the number the next feature gets,
        `panel` the id of the section it lies in where that is not the
        first; `side` -1 looks at the mirrored half, `end` at the wing's own
        flat end instead of a cut."""
        face = f"F{next_feature}:bottom"
        if end:
            face = f"{uid}:tip" + ("(m)" if side < 0 else "")
            next_feature -= 1
        else:
            self.add({"type": "box", "plane": {"type": "fixed", "origin": [0, 0, side * z],
                                               "normal": [0, 0, side], "x_axis": [1, 0, 0]},
                      "corner": [-2000, -2000], "length": 4000, "width": 4000, "height": 4000,
                      "operation": "cut", "participants": [body]})
        self.add({"type": "construction_plane",
                  "definition": {"type": "offset", "plane": "xy", "distance": side * z}})
        self.cmd("sketch.create", plane=f"F{next_feature + 1}")
        # Of both halves, a cut at the root leaves the other one.
        names = [n for n in (panel, "m" if (side < 0) != (z == 0) else None) if n]
        # Shares of the mean line's station: 0.0025, 0.05, 0.3 and 0.7.
        pick = [round(math.sqrt(x) * POINTS) for x in (0.0, 0.0025, 0.05, 0.3, 0.7, 1.0)]
        for name, points in zip(("upper", "lower"), wing.section(z, pick=pick)):
            own = f"{uid}:{name}" + (f"({','.join(names)})" if names else "")
            points = [[round(v, 6) for v in p] for p in points]
            self.expect(query={"query": "plane_geometry", "sketch": f"F{next_feature + 2}"},
                        some={"source": "E{%s}" % "|".join(sorted((own, face))),
                              "kind": "spline",
                              "geometry": {"runs": {"tolerance": within, "ends": [points[0], points[-1]],
                                                    "through": points[1:-1]}}})
        self.undo(2 if end else 3)

    def run(self, cli, work, name, design=None, save=None):
        """The answers by name; a step that fails ends the test. The design
        `design` is opened first, the result kept as `save`."""
        script, answers = (os.path.join(work, f"{name}{end}.json") for end in ("", "-answers"))
        with open(script, "w", encoding="utf-8") as f:
            json.dump(self.steps, f, indent=1)
        arguments = [cli, "run", script, "--answers", answers]
        arguments += ["--open", design] if design else []
        arguments += ["--save", save] if save else []
        done = timed_run(name, arguments, cwd=work)
        if done.returncode != 0:
            raise RuntimeError(f"{name} ({done.returncode}):\n{done.stdout[-3000:]}{done.stderr[-3000:]}")
        got = load(answers)
        check(len(got) == len(self.steps), f"{name}: {len(got)} answers of {len(self.steps)} steps")
        for i, uid in self.states:
            row = next((f for f in got[i]["features"] if uid in (f["uid"], f["name"])), None)
            check(row and row["status"] == "ok",
                  f"{name}: after step {i} {uid} is {row and (row['status'], row['error'])}, not ok")
        return {key: got[i] for key, i in self.names.items()}


def check_near(value, expected, within, what):
    check(isinstance(value, (int, float)) and abs(value - expected) <= within,
          f"{what}: {value}, expected {expected} within {within}")


def check_sound(answer, count, what):
    """`check_geometry` found so many valid closed solids and nothing wrong."""
    bodies = answer["bodies"]
    check(len(bodies) == count, f"{what}: {len(bodies)} bodies, not {count}")
    for body in bodies:
        check(body["kind"] == "solid" and body["valid"] and "intersections_failed" not in body,
              f"{what}: no valid solid: {body}")
    check(answer["findings"] == [], f"{what}: check_geometry finds {json.dumps(answer['findings'])[:2000]}")


def edge_ends(answer, name):
    """The two ends of the one edge of that name, the inner one first."""
    found = [e for e in answer if e["name"] == name]
    check(len(found) == 1, f"{len(found)} edges {name} of {[e['name'] for e in answer]}")
    return sorted((found[0]["start"], found[0]["end"]), key=lambda p: abs(p[2]))


def run_cases(cases, args):
    """Runs the test's cases in order, or the ones named, and tells each. A
    wrong value ends neither its case nor the test, so that one run tells
    everything that is wrong; a script that did not run ends its case."""
    wrong = []

    def told(message):
        wrong.append(message)
        print(f"FAIL: {message}", flush=True)
    reported_designs.fail = told
    os.makedirs(args.work, exist_ok=True)
    known = {case.__name__: case for case in cases}
    for name in args.case or known:
        before = len(wrong)
        try:
            known[name](args.cli, os.path.abspath(args.work))
        except Exception as error:
            # After a wrong value what is read next may not be there.
            told(f"{name}: {type(error).__name__}: {error}")
            traceback.print_exc(limit=-3)
        print(f"{name}: {'ok' if len(wrong) == before else 'failed'}", flush=True)
    if wrong:
        sys.exit(f"FAIL: {len(wrong)} wrong")
