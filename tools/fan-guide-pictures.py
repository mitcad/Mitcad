#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The user guide's drawings of the three types of a fan (mitcad#8138).

    python3 -I tools/fan-guide-pictures.py

Writes docs/images/fan/axial.svg, ducted.svg and blower.svg: the fans that
Fan's panel starts with (a 120 mm axial fan, a 70 mm ducted fan and an 80 mm
blower), seen from the front and cut along the shaft. Run it again after a
change here; the pictures are not edited by hand.
"""
import math
import pathlib

OUT = pathlib.Path(__file__).resolve().parent.parent / "docs" / "images" / "fan"

STYLE = """
    text { font: 13px sans-serif; fill: #2b3a4a }
    .head { font-weight: bold; font-size: 15px }
    .small { font-size: 12px; fill: #5a6775 }
    .value { fill: #b45309; font-weight: bold }
    .flowname { fill: #1f5fc0; font-weight: bold }
    path, circle { fill: none; stroke-linejoin: round }
    .rotor { fill: #9cc0ec; stroke: #2b3a4a; stroke-width: 1.3 }
    .hub { fill: #7fa9dc; stroke: #2b3a4a; stroke-width: 1.3 }
    .still { fill: #e3e9f0; stroke: #2b3a4a; stroke-width: 1.3; fill-rule: evenodd }
    .seen { fill: #c9d3de; stroke: #2b3a4a; stroke-width: 1 }
    .hole { fill: #ffffff; stroke: #2b3a4a; stroke-width: 1.1 }
    .ghost { stroke: #5a6775; stroke-width: 1; stroke-dasharray: 9 3 2 3 }
    .dim { stroke: #b45309; stroke-width: 1.2; marker-start: url(#value); marker-end: url(#value) }
    .lead { stroke: #b45309; stroke-width: 1 }
    .turn { stroke: #b45309; stroke-width: 1.8; marker-end: url(#value) }
    .flow { stroke: #1f5fc0; stroke-width: 2.2; marker-end: url(#flow) }"""


def marker(name, color):
    return (f'    <marker id="{name}" viewBox="0 0 10 10" refX="10" refY="5" markerWidth="8" markerHeight="8" '
            f'markerUnits="userSpaceOnUse" orient="auto-start-reverse"><path d="M0 1 L10 5 L0 9 Z" fill="{color}" '
            f'style="fill: {color}"/></marker>')


class Drawing:
    """A picture; `at` puts millimeters (x right, y up) on it."""

    def __init__(self, title, width, height):
        self.title, self.width, self.height, self.out = title, width, height, []
        self.origin, self.scale = (0.0, 0.0), 1.0

    def view(self, x, y, scale):
        self.origin, self.scale = (x, y), scale

    def at(self, p):
        return self.origin[0] + self.scale * p[0], self.origin[1] - self.scale * p[1]

    def path(self, loops, style, close=True):
        loops = loops if isinstance(loops[0][0], (list, tuple)) else [loops]
        d = " ".join("M" + " L".join("{:.1f} {:.1f}".format(*self.at(p)) for p in loop) + (" Z" if close else "")
                     for loop in loops)
        self.out.append(f'  <path d="{d}" class="{style}"/>')

    def line(self, a, b, style):
        self.path([a, b], style, False)

    def circle(self, center, radius, style):
        x, y = self.at(center)
        self.out.append(f'  <circle cx="{x:.1f}" cy="{y:.1f}" r="{self.scale * radius:.1f}" class="{style}"/>')

    def arc(self, radius, start, end, style):
        self.path([polar(radius, start + (end - start) * i / 30) for i in range(31)], style, False)

    def text(self, p, words, style="", anchor="middle", down=0.0):
        x, y = self.at(p)
        style = f' class="{style}"' if style else ""
        self.out.append(f'  <text x="{x:.1f}" y="{y + down:.1f}" text-anchor="{anchor}"{style}>{words}</text>')

    def told(self, p, q, words, anchor="start"):
        """A value's name beside a line to what it is."""
        self.line(p, q, "lead")
        self.text(q, words, "value", anchor, 4.0)

    def write(self, name):
        head = [
            '<?xml version="1.0" encoding="UTF-8"?>',
            "<!-- SPDX-License-Identifier: MIT -->",
            "<!-- Written by tools/fan-guide-pictures.py; do not edit by hand. -->",
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {self.width} {self.height}" width="{self.width}" '
            f'height="{self.height}" role="img" aria-labelledby="title">',
            f'  <title id="title">{self.title}</title>',
            "  <defs>", f"    <style>{STYLE}", "    </style>",
            marker("value", "#b45309"), marker("flow", "#1f5fc0"), "  </defs>",
            f'  <rect width="{self.width}" height="{self.height}" fill="#ffffff"/>',
        ]
        OUT.mkdir(parents=True, exist_ok=True)
        (OUT / name).write_text("\n".join(head + self.out + ["</svg>", ""]), encoding="utf-8")


def polar(radius, degrees):
    return radius * math.cos(math.radians(degrees)), radius * math.sin(math.radians(degrees))


def turned(p, degrees):
    c, s = polar(1.0, degrees)
    return p[0] * c - p[1] * s, p[0] * s + p[1] * c


def box(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


def between(rows, r):
    """A value of the stations (radius, value) at `r`."""
    for (a, x), (b, y) in zip(rows, rows[1:]):
        if r <= b:
            return x + (y - x) * max(0.0, r - a) / (b - a)
    return rows[-1][1]


def blade(chords, angles, axis, hub, tip):
    """A blade's outline from the front, the first one along x: the chord
    turned by its angle, its leading edge ahead (counterclockwise seen from
    the front)."""
    ahead, behind = [], []
    for i in range(41):
        r = hub + (tip - hub) * i / 40
        wide = between(chords, r) * math.cos(math.radians(between(angles, r)))
        for side, y in ((ahead, axis * wide), (behind, (axis - 1) * wide)):
            side.append(((max(r * r - y * y, 0.0)) ** 0.5, y))
    return ahead + behind[::-1]


def reach(chords, angles, axis, r):
    """How far a blade goes to the front and to the back at `r`."""
    high = between(chords, r) * math.sin(math.radians(between(angles, r)))
    return axis * high, (axis - 1) * high


def side_blade(drawing, chords, angles, axis, hub, tip):
    """The blades up and down in the view from the side, the front left."""
    radii = [hub + (tip - hub) * i / 20 for i in range(21)]
    for up in (1, -1):
        drawing.path([(-reach(chords, angles, axis, r)[0], up * r) for r in radii]
                     + [(-reach(chords, angles, axis, r)[1], up * r) for r in reversed(radii)], "rotor")


def axial():
    size, depth, inset, spacing, hole, corner = 120.0, 25.0, 1.0, 105.0, 4.3, 4.8
    rotor, gap, hub, length, wall = 56.6, 1.0, 22.75, 20.0, 1.8
    mount, thick, struts, strut, lean = 22.75, 2.5, 4, 3.6, 15.0
    chords = [(0.42 * rotor, 19.2), (0.7 * rotor, 24.0), (rotor, 29.0)]
    angles = [(0.42 * rotor, 42.0), (0.7 * rotor, 30.0), (rotor, 22.0)]
    d = Drawing("An axial fan from the front, with its rotor in a square frame, and cut along the shaft, with the motor "
                "cup, the tip gap and the motor mount behind the rotor", 900, 520)
    d.view(235, 270, 3.0)
    d.text((0, 0), "From the front", "head", down=-222)
    half, opening = 0.5 * size, rotor + gap
    outline = []
    for x, y, start in ((1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270)):
        for i in range(9):
            p = polar(corner, start + 90 * i / 8)
            outline.append((x * (half - corner) + p[0], y * (half - corner) + p[1]))
    d.path([outline, [polar(opening, 3 * i) for i in range(120)]], "still")
    for i in range(struts):
        a, b = polar(mount - 2, 45 + 90 * i), polar(opening, 45 + 90 * i + lean)
        way = math.atan2(b[1] - a[1], b[0] - a[0])
        off = (-0.5 * strut * math.sin(way), 0.5 * strut * math.cos(way))
        d.path([(a[0] + off[0], a[1] + off[1]), (b[0] + off[0], b[1] + off[1]),
                (b[0] - off[0], b[1] - off[1]), (a[0] - off[0], a[1] - off[1])], "seen")
    one = blade(chords, angles, 0.5, hub - 1, rotor)
    for i in range(7):
        d.path([turned(p, 360 * i / 7) for p in one], "rotor")
    d.circle((0, 0), hub, "hub")
    d.circle((0, 0), 2.3, "hole")
    for x in (-1, 1):
        for y in (-1, 1):
            d.circle((x * spacing / 2, y * spacing / 2), 0.5 * hole, "hole")
    d.arc(15, 200, 330, "turn")
    d.text((0, -9), "Rotation", "small")
    y = -half - 6
    d.line((-spacing / 2, y), (spacing / 2, y), "dim")
    d.text((0, y), "Hole Spacing", "value", down=17)
    d.text((0, half + 3), "Frame Size", "value")

    d.view(640, 270, 3.0)
    d.text((0, 0), "Cut along the shaft", "head", down=-222)
    front = -0.5 * length - inset  # x to the right, the way the air goes
    back = front + depth
    for up in (1, -1):
        d.path(box(front, up * half, back, up * opening), "still")
        inside = back - thick
        d.path(box(inside, up * mount, back, up * opening), "seen")
    d.path(box(back - thick, -mount, back, mount), "still")
    side_blade(d, chords, angles, 0.5, hub, rotor)
    x0, x1 = -0.5 * length, 0.5 * length
    d.path([(x0, hub), (x1, hub), (x1, hub - wall), (x0 + wall, hub - wall), (x0 + wall, 2.3), (x0, 2.3)], "hub")
    d.path([(x0, -hub), (x1, -hub), (x1, wall - hub), (x0 + wall, wall - hub), (x0 + wall, -2.3), (x0, -2.3)], "hub")
    d.line((-32, 0), (30, 0), "ghost")
    d.line((-46, 40), (-20, 40), "flow")
    d.text((-46, 43), "Air", "flowname", "start")
    d.line((22, 40), (46, 40), "flow")
    d.line((front, -half - 6), (back, -half - 6), "dim")
    d.text((0.5 * (front + back), -half - 6), "Frame Depth", "value", down=17)
    d.told((4, rotor + 0.5 * gap), (24, 62), "Tip Gap")
    d.told((x1 - 3, hub - 0.5 * wall), (24, 14), "Motor Cup")
    d.told((back - 1, -14), (24, -14), "Motor Mount")
    d.told((back - 1, -40), (24, -40), "Struts")
    d.write("axial.svg")


def ducted():
    rotor, gap, hub, length, nose = 35.0, 0.4, 16.0, 21.0, 24.0
    wall, front, whole, lip, narrow, area = 1.4, 17.5, 81.2, 4.9, 17.5, 0.9
    behind, housing, tail, motor, deep, chord = 4.2, 35.0, 28.0, 13.9, 29.5, 21.0
    chords = [(0.5 * rotor, 16.8), (0.75 * rotor, 16.8), (rotor, 15.4)]
    angles = [(0.5 * rotor, 50.0), (0.75 * rotor, 37.0), (rotor, 29.0)]
    d = Drawing("A ducted fan cut along the shaft: the inlet lip, the rotor with its spinner, the stator blades that hold "
                "the motor housing with its tail cone, and the outlet nozzle", 900, 505)
    d.view(330, 270, 5.0)
    d.text((22, 0), "Cut along the shaft", "head", down=-245)
    opening = rotor + gap
    end = whole - front
    start = end - narrow
    # The outlet's free area is this share of the swept area; the tail is
    # `cone` thick there.
    begins = 0.5 * length + behind + housing
    cone = max(0.0, hub * (1 - (end - begins) / tail))
    out = math.sqrt(area * (rotor * rotor - hub * hub) + cone * cone)
    for up in (1, -1):
        inner = [(-front + lip - lip * math.cos(math.radians(a)), opening + lip - lip * math.sin(math.radians(a)))
                 for a in range(0, 91, 10)]
        outer = [(-front + lip - (lip - wall) * math.cos(math.radians(a)),
                  opening + lip - (lip - wall) * math.sin(math.radians(a))) for a in range(90, -1, -10)]
        shape = inner + [(start, opening), (end, out), (end, out + wall), (start, opening + wall)] + outer
        vane = [(0.5 * length + behind + 3, hub - 0.5), (0.5 * length + behind + 3, opening + 0.3),
                (0.5 * length + behind + 3 + chord * math.cos(math.radians(14)), opening + 0.3),
                (0.5 * length + behind + 3 + chord * math.cos(math.radians(22)), hub - 0.5)]
        d.path([(x, up * y) for x, y in vane], "seen")
        d.path([(x, up * y) for x, y in shape], "still")
        x0 = 0.5 * length + behind
        d.path([(x, up * y) for x, y in [(x0, hub), (begins, hub), (begins + tail, 0), (x0 + deep, 0), (x0 + deep, motor),
                                         (x0, motor)]], "still")
    side_blade(d, chords, angles, 0.4, hub, rotor)
    spinner = [(-0.5 * length - nose * math.sin(math.radians(a)), hub * math.cos(math.radians(a)))
               for a in range(90, -1, -6)]
    lower = [(x, -y) for x, y in reversed(spinner)]
    d.path(spinner + [(0.5 * length, hub), (0.5 * length, -hub)] + lower, "hub")
    d.line((-52, 0), (86, 0), "ghost")
    d.line((-62, 24), (-28, 24), "flow")
    d.text((-62, 26), "Air", "flowname", "start")
    d.line((68, 24), (96, 24), "flow")
    d.told((-front + 2, opening + 3), (-30, 41), "Inlet Lip", "end")
    d.told((4, rotor + 0.5 * gap), (10, 43), "Tip Gap")
    d.told((0.5 * length + 12, 27), (30, 43), "Stator Blades")
    d.told((start + 8, 0.5 * (opening + out) + 0.5), (62, 43), "Outlet Nozzle")
    d.told((-24, -8), (-36, -20), "Spinner", "end")
    d.told((begins + 10, -8), (76, -24), "Tail Cone")
    d.text((0.5 * length + behind + 0.5 * deep, 5), "Room for Motor", "value")
    d.line((-front, -43), (end, -43), "dim")
    d.text((0.5 * (end - front), -43), "Duct Length", "value", down=17)
    d.write("ducted.svg")


def blower():
    outer, eye, widths, plate, thick, shroud = 40.0, 20.0, (20.0, 14.4), 1.6, 1.2, 1.2
    first, last, count = 30.0, 45.0, 9
    tongue, growth, wide, height, long, wall, floor = 4.8, 33.5, 26.5, 32.0, 48.0, 2.0, 1.6
    hub, high, bore = 11.25, 19.2, 1.2
    d = Drawing("A blower from the front without its lid, the wheel in the spiral housing that grows from the tongue to "
                "the outlet, and cut along the shaft with the lid", 1000, 500)
    d.view(300, 235, 2.7)
    d.text((0, 0), "From the front, without the lid", "head", down=-208)
    begin = outer + tongue

    def spiral(off):
        return [polar(begin + growth * i / 120 + off, -90 + 3 * i) for i in range(121)]

    low = -(begin + wall + height)
    inside = spiral(0) + [(long, low), (long, -begin - wall)]
    outside = spiral(wall) + [(long, low - wall), (long, low), (0, -begin - growth)] + spiral(0)[::-1]
    d.path(inside, "seen")
    d.path(outside, "still")
    d.path([(0, -begin), (long, -begin), (long, -begin - wall), (0, -begin - wall)], "still")
    d.circle((0, 0), outer, "hole")
    turned_by, line = 0.0, []
    for i in range(41):
        r = eye + (outer - eye) * i / 40
        beta = math.radians(first + (last - first) * i / 40)
        if i:
            turned_by -= (outer - eye) / 40 / (r * math.tan(beta))
        line.append((r, turned_by, beta))
    sides = [[], []]
    for r, turn, beta in line:
        p, c, s = polar(r, math.degrees(turn)), math.cos(turn), math.sin(turn)
        ahead = (math.cos(beta) * c - math.sin(beta) * s, math.cos(beta) * s + math.sin(beta) * c)
        for side, off in zip(sides, (thick, -thick)):  # twice as thick as it is, to be seen
            side.append((p[0] + off * ahead[0], p[1] + off * ahead[1]))
    for i in range(count):
        d.path([turned(p, 360 * i / count) for p in sides[0] + sides[1][::-1]], "rotor")
    d.circle((0, 0), hub, "hub")
    d.circle((0, 0), bore, "hole")
    d.arc(46, 65, 115, "turn")
    d.text((0, 50), "Rotation", "small")
    middle = -begin - wall - 0.5 * height
    d.line((long - 8, middle), (long + 22, middle), "flow")
    d.text((long + 22, middle), "Air", "flowname", "start", -8)
    d.told((2, -begin - 1), (long + 8, -36), "Tongue")
    d.line(polar(outer, 180), polar(begin + growth * 0.75, 180), "dim")
    d.text((-begin - 0.4 * growth, 4), "grows", "small")
    d.line((long + 5, -begin - wall), (long + 5, low), "dim")
    d.text((long + 9, low + 4), "Outlet Height", "value", "start")

    d.view(790, 235, 2.7)
    d.text((0, 0), "Cut along the shaft", "head", down=-208)
    # x to the right is to the back; the wheel's back lies at 0.
    back = floor
    front = back - wide
    top, bottom = begin + 0.5 * growth, -(begin + growth)
    d.path(box(back, top + wall, back + wall, bottom - wall), "still")
    for y in (top, bottom):
        d.path(box(front, y, back, y + (wall if y > 0 else -wall)), "still")
    for up, y in ((1, top + wall), (-1, bottom - wall)):
        d.path(box(front - wall, up * eye, front, y), "still")
        d.path([(-plate, up * eye), (-plate, up * outer), (-plate - widths[1], up * outer),
                (-plate - widths[0], up * eye)], "rotor")
        d.path([(-plate - widths[1], up * outer), (-plate - widths[1] - shroud, up * outer),
                (-plate - widths[0] - shroud, up * eye), (-plate - widths[0], up * eye)], "hub")
    d.path(box(-plate, -outer, 0, outer), "hub")
    d.path(box(-high, -hub, 0, hub), "hub")
    d.line((-44, 0), (22, 0), "ghost")
    d.line((-58, 12), (-28, 12), "flow")
    d.text((-58, 15), "Air", "flowname", "start")
    d.told((front - 1, 45), (-38, 60), "Lid", "end")
    d.told((-plate - 18.5, 30), (-38, 34), "Shroud", "end")
    d.told((-0.8, -30), (14, -30), "Back Plate")
    d.line((front, bottom - 8), (back, bottom - 8), "dim")
    d.text((0.5 * (front + back), bottom - 8), "Housing Width", "value", down=17)
    d.write("blower.svg")


if __name__ == "__main__":
    axial()
    ducted()
    blower()
