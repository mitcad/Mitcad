#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Checks the sketches tools/ui-scripts/sketch-ellipse-end-hold.mitcad-ui
captured (mitcad#6370, an ellipse's clicks held where they snapped) in its
work folder, before.json before anything was drawn and one per ellipse:
- the end of the major axis clicked on a midpoint, a point, a line or the
  origin is there and held there by the constraint of that snap, whichever
  radius is the larger;
- a rim click on a midpoint is held: the major end there when the axes
  turned, else a point at the midpoint that the ellipse runs through;
- after the construction line was dragged, the held place is at its new
  middle and the ellipse went with it;
- an ellipse drawn on nothing turns its axes as before and holds nothing, and
  with Add constraints while drawing off the clicked point is the ellipse's
  own and no constraint is added.

Usage: sketch-ellipse-end-hold-verify.py <work folder>
"""
import json
import math
import os
import sys

NEAR = 1e-6
# A click on nothing lands on a pixel: this far from its sketch place.
PIXEL = 0.6
CENTER = (0.0, -10.0)


class Sketch:
    """A captured sketch and what was drawn in it since `before`."""

    def __init__(self, folder, name, before=None):
        with open(os.path.join(folder, name + ".json"), encoding="utf-8") as f:
            data = json.load(f)
        self.entities = {e["id"]: e for e in data["entities"]}
        self.constraints = [
            {k: v for k, v in c.items() if k not in ("id", "state")} for c in data.get("constraints") or []
        ]
        self.dimensions = data.get("dimensions") or []
        old = [] if before is None else before.constraints
        self.added = [c for c in self.constraints if c not in old]
        self.ellipse = next((e for e in self.entities.values() if e["type"] == "ellipse"), None)

    def at(self, point):
        return self.entities[point]["at"]

    def middle(self, line):
        a, b = self.at(self.entities[line]["start"]), self.at(self.entities[line]["end"])
        return ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)

    def radii(self):
        """The radius to the major end and the one across it."""
        g = self.ellipse["geometry"]
        return g["major_radius"], g["minor_radius"]

    def off_ellipse(self, place):
        """How far `place` is off the ellipse, as a part of its radii."""
        c, m = self.at(self.ellipse["center"]), self.at(self.ellipse["major"])
        first, other = self.radii()
        u = ((m[0] - c[0]) / first, (m[1] - c[1]) / first)
        d = (place[0] - c[0], place[1] - c[1])
        return abs(math.hypot((d[0] * u[0] + d[1] * u[1]) / first, (d[1] * u[0] - d[0] * u[1]) / other) - 1)

    def holds(self, kind, point, key, entity):
        return any(c["type"] == kind and c.get("point") == point and c.get(key) == entity for c in self.added)


def distance(a, b):
    return math.hypot(a[0] - b[0], a[1] - b[1])


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    folder = sys.argv[1]
    before = Sketch(folder, "before")
    failed = []

    def check(good, text):
        print(f"{'ok  ' if good else 'FAIL:'} {text}")
        if not good:
            failed.append(text)

    def line_from(start):
        for e in before.entities.values():
            if e["type"] == "line" and distance(before.at(e["start"]), start) < NEAR:
                return e["id"]
        raise SystemExit(f"the design has no line from {start}")

    above, beside, level = line_from((0, 15)), line_from((25, -10)), line_from((-55, 20))
    left = next(
        i for i, e in before.entities.items() if e["type"] == "point" and distance(e["at"], (-30, -10)) < NEAR
    )

    def drawn(name):
        s = Sketch(folder, name, before)
        if s.ellipse is None:
            raise SystemExit(f"{name}: no ellipse was drawn")
        return s

    def end_at(name, s, place, first, other, tolerance):
        """The major end at `place`, the radii `first` to it and `other`."""
        major = s.at(s.ellipse["major"])
        radii = s.radii()
        check(distance(major, place) < NEAR, f"{name}: the major end {major} is at {place}")
        check(abs(radii[0] - first) < NEAR and abs(radii[1] - other) < tolerance,
              f"{name}: the radii {radii} are {first} to the major end and {other} across")

    def end_held_at_middle(name, s, line):
        major = s.ellipse["major"]
        check(s.holds("midpoint", major, "curve", line), f"{name}: a Midpoint holds the major end on {line}")
        check(distance(s.at(major), s.middle(line)) < NEAR, f"{name}: the major end is at the middle of {line}")

    def through_middle(name, s, line):
        points = [c["point"] for c in s.added if c["type"] == "midpoint" and c.get("curve") == line]
        held = [p for p in points if s.holds("coincident", p, "entity", s.ellipse["id"])]
        check(len(held) == 1, f"{name}: one point at the middle of {line} is held on the ellipse: {held}")
        off = s.off_ellipse(s.middle(line))
        check(off < NEAR, f"{name}: the ellipse runs through the middle of {line} ({off:.2e} off)")

    def moved(name, s):
        way = distance(s.middle(above), before.middle(above))
        check(way > 1, f"{name}: the drag moved the line's middle by {way:.3f} mm")
        check(distance(s.at(s.ellipse["center"]), CENTER) < NEAR, f"{name}: the center stayed")

    for name in ("reported", "reported-dragged"):
        s = drawn(name)
        if name == "reported":
            end_at(name, s, (30, -10), 30, 30, NEAR)
        else:
            moved(name, s)
        end_held_at_middle(name, s, beside)
        through_middle(name, s, above)

    for name in ("rim", "rim-dragged"):
        s = drawn(name)
        if name == "rim":
            end_at(name, s, (0, 20), 30, 20, NEAR)
        else:
            moved(name, s)
        end_held_at_middle(name, s, above)
        kinds = [d["type"] for d in s.dimensions]
        check(kinds == ["minor_radius"], f"{name}: the typed radius dimensions the minor radius: {kinds}")
        check(abs(s.radii()[1] - 20) < NEAR, f"{name}: the typed radius is 20 mm: {s.radii()[1]}")

    s = drawn("loose")
    through_middle("loose", s, above)
    check(abs(s.radii()[1] - math.hypot(20, 3)) < PIXEL and s.radii()[0] > 29,
          f"loose: the axes turned, the second click's radius is the minor one: {s.radii()}")

    for name, across, tolerance in (("farther", 42, PIXEL), ("farther-dragged", None, 0), ("nearer", 20, PIXEL)):
        s = drawn(name)
        if across is None:
            moved(name, s)
        else:
            end_at(name, s, (0, 20), 30, across, tolerance)
        end_held_at_middle(name, s, above)

    s = drawn("point")
    end_at("point", s, (-30, -10), 30, 36, PIXEL)
    check(s.holds("coincident", s.ellipse["major"], "entity", left), "point: a Coincident holds the major end on it")

    s = drawn("curve")
    major = s.at(s.ellipse["major"])
    check(abs(major[1] - 20) < NEAR and abs(major[0] + 30) < PIXEL, f"curve: the major end {major} is on the line")
    check(s.radii()[1] > s.radii()[0], f"curve: the rim click was the farther one: {s.radii()}")
    check(s.holds("coincident", s.ellipse["major"], "entity", level), "curve: a Coincident holds the major end on it")

    s = drawn("origin")
    end_at("origin", s, (0, 0), 10, 18, PIXEL)
    fixed = [
        i
        for i, e in s.entities.items()
        if e["type"] == "point" and e.get("fixed") and distance(e["at"], (0, 0)) < NEAR
    ]
    check(len(fixed) == 1 and s.holds("coincident", s.ellipse["major"], "entity", fixed[0]),
          f"origin: a Coincident holds the major end on the sketch's origin point {fixed}")

    s = drawn("free")
    first, other = s.radii()
    c, m = s.at(s.ellipse["center"]), s.at(s.ellipse["major"])
    check(abs(first - 18) < PIXEL and abs(other - 10) < PIXEL, f"free: the radii are 18 and 10 mm: {first}, {other}")
    check(abs(m[0] - c[0]) < 2 * PIXEL, f"free: the axes turned, the major end {m} is above or below the center {c}")
    check(not s.added, f"free: nothing is held: {s.added}")

    s = drawn("off")
    check(s.ellipse["major"] == left, f"off: the clicked point {left} is the ellipse's own: {s.ellipse['major']}")
    check(abs(s.radii()[1] - 30) < NEAR, f"off: the ellipse runs through the rim click: {s.radii()}")
    check(not s.added, f"off: no constraint is added: {s.added}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
