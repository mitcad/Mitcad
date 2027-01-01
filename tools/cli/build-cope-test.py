#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Tube ends coped to another tube with the real kernel (mitcad#7286).

A main tube along X and braces to it, their sections drawn in sketches and
their lines in a 3D sketch, their ends at the main tube coped by the Ends
command's joint. Each brace is measured against the closed form of a tube
cut by the other's outer surface:

- round on round square to it, at 45 degrees, and at 60 degrees 7 mm
  beside its axis (the one whose template has a right side out);
  round on square; square on round: with gaps from 0 to 1.5 mm. The cut's
  face lies on the main tube's surface moved out by the gap, all round, the
  volume is the closed form's, and nothing overlaps;
- two braces at one point of the main tube: the first as if it was alone,
  the second cut to it too, the gap between all three;
- each end's template: as long as the tube's circumference, its outline the
  cut's, seen from outside; on a cut sheet it is written as DXF and SVG;
- the Cut List's length to saw is the longest side, with the angle;
- the same after both tubes' diameters change;
- a beam square to a beam of the same section, without a gap and with one:
  its flanges are cut so that its web reaches the other's web, the volume is
  worked out by hand, and nothing overlaps;
- a brace that ends short of the tube is refused in words.

  python3 build-cope-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import re

import test_time_scale
from steel_frames import Frame, beam_section, check, close, fail, round_section, square_section
from timed_server import TimedServer

TIMEOUT = test_time_scale.limit(60)
# What the ticket asks of the gap and the template, mm.
NEAR = 0.01
# Volumes against the closed form, relative.
VOLUME = 1e-4
LENGTH = 400.0


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


class Tube:
    """A tube's section: round by its radius or square by half its width."""

    def __init__(self, reach, wall, square=False):
        self.reach, self.wall, self.square = reach, wall, square

    def sketch(self):
        return (square_section(2 * self.reach, self.wall) if self.square
                else round_section(self.reach, self.wall))

    def around(self):
        return 8 * self.reach if self.square else math.tau * self.reach

    def outline(self, way):
        """The outline's point (u, v) `way` round from the +u axis."""
        if not self.square:
            angle = way / self.reach
            return self.reach * math.cos(angle), self.reach * math.sin(angle)
        r = self.reach
        way %= 8 * r
        for start, (u, v), (du, dv) in ((0, (r, 0), (0, 1)), (r, (r, r), (-1, 0)), (3 * r, (-r, r), (0, -1)),
                                        (5 * r, (-r, -r), (1, 0)), (7 * r, (r, -r), (0, 1))):
            length = r if start in (0, 7 * r) else 2 * r
            if way <= start + length:
                return u + du * (way - start), v + dv * (way - start)
        return r, 0.0

    def area_points(self):
        """Points spread over the wall with the area each stands for."""
        out = []
        if self.square:
            n = 200
            step = 2 * self.reach / n
            inner = self.reach - self.wall
            sub = 10
            # Strips along v, the wall's edges on their borders.
            for i in range(sub):
                w = self.wall / sub
                at = inner + (i + 0.5) * w
                for k in range(n):
                    along = -self.reach + (k + 0.5) * step
                    out += [(at, along, w * step), (-at, along, w * step)]
                m = n
                short = 2 * inner / m
                for k in range(m):
                    along = -inner + (k + 0.5) * short
                    out += [(along, at, w * short), (along, -at, w * short)]
            return out
        rings, spokes = 20, 720
        width = self.wall / rings
        for i in range(rings):
            r = self.reach - self.wall + (i + 0.5) * width
            for k in range(spokes):
                a = math.tau * (k + 0.5) / spokes
                out.append((r * math.cos(a), r * math.sin(a), r * width * math.tau / spokes))
        return out


class Brace:
    """A brace of `tube` that leaves the main tube's axis at `at` along X,
    `beside` along Y, `angle` degrees from the +X axis, up."""

    def __init__(self, tube, angle, beside=0.0, at=0.0, gap=0.0):
        self.tube, self.beside, self.at, self.gap = tube, beside, at, gap
        self.degrees = angle
        a = math.radians(angle)
        self.cos, self.sin = math.cos(a), math.sin(a)

    def line(self):
        start = [self.at, self.beside, 0.0]
        return start, [self.at + LENGTH * self.cos, self.beside, LENGTH * self.sin]

    def height(self, main, u, v):
        """How far along the brace its line at (u, v) comes out of the main
        tube grown by the gap: u across it in the plane of the axes, v along
        Y."""
        grown = main.reach + self.gap
        z = grown if main.square else math.sqrt(grown * grown - (self.beside + v) ** 2)
        return (z + u * self.cos) / self.sin

    def volume(self, main):
        return sum((LENGTH - self.height(main, u, v)) * area for u, v, area in self.tube.area_points())

    def heights(self, main):
        n = 4000
        ways = [self.tube.around() * k / n for k in range(n)]
        return [self.height(main, *self.tube.outline(w)) for w in ways]


def check_template(frame, member, brace, main, what):
    """The end's template: seen from outside with the end up, the way round
    goes counter-clockwise about the axis out of the end; where it starts is
    the section's own: a round one's axis or a square one's corner, some
    eighths of the way round from the plane of the axes."""
    flat = frame.ask({"query": "cope_template", "component": member, "end": "a"})
    around = brace.tube.around()
    close(flat["around"], around, f"{what}: the template's length", NEAR)
    points = flat["points"]
    close(points[0][0], 0.0, f"{what}: the template's start", NEAR)
    close(points[-1][0], around, f"{what}: the template's end", NEAR)
    close(points[0][1], points[-1][1], f"{what}: the template closes", NEAR)
    check(len(points) > around / 2, f"{what}: {len(points)} points")
    low = min(brace.heights(main))
    high = max(brace.heights(main))
    close(flat["height"], high - low, f"{what}: the template's height", NEAR)

    # The end looks down: the template's up is towards the main tube, and
    # heights along the brace turn into depths from its longest side.
    def off(eighth):
        worst = 0.0
        for way, height in points:
            u, v = brace.tube.outline(way + eighth * around / 8)
            worst = max(worst, abs((high - brace.height(main, u, -v)) - height))
        return worst

    best = min(off(k) for k in range(8))
    check(best <= NEAR, f"{what}: the template's outline is {best} mm off the cut")
    return flat


def check_brace(frame, member, main_member, brace, main, what, alone=True):
    """A coped brace against the closed form and the main tube."""
    bodies = frame.bodies()
    body, other = bodies[member], bodies[main_member]
    if alone:
        expected = brace.volume(main)
        close(body["volume"], expected, f"{what}: volume", VOLUME * expected)
    else:
        check(body["volume"] < brace.volume(main) - 1, f"{what}: cut to the brace before it too")
    close(frame.distance(body, other), brace.gap, f"{what}: the gap", NEAR)
    grown = main.reach + brace.gap
    if main.square:
        # The cut lies in the plane of the main tube's top, moved out.
        cut = [f for f in frame.faces(body, "plane")
               if abs(abs(f["normal"][2]) - 1) < 1e-6 and f["origin"][2] < grown + 1]
        check(cut, f"{what}: no face of the cut")
        for face in cut:
            close(face["origin"][2], grown, f"{what}: the cut's plane", NEAR)
    else:
        # The cut lies on the main tube's surface moved out: the same gap
        # all round.
        cut = [f for f in frame.faces(body, "cylinder") if abs(abs(f["axis"][0]) - 1) < 1e-6]
        check(cut, f"{what}: no face of the cut")
        for face in cut:
            close(face["radius"], grown, f"{what}: the cut's radius", NEAR)
            close(math.hypot(face["origin"][1], face["origin"][2]), 0.0, f"{what}: the cut's axis", NEAR)
    row = frame.cut_row(member)
    if alone:
        close(row["length"], LENGTH - min(brace.heights(main)), f"{what}: the length to saw", NEAR)
    angle = math.radians(min(brace.degrees, 180 - brace.degrees))
    close(row["coped"]["a"], angle, f"{what}: the angle", 1e-6)
    check(row["coped"]["b"] is None, f"{what}: {row['coped']}")


def cope(frame, member, brace):
    frame.run({"cmd": "build_edit", "component": member,
               "joint": {"end": "a", "condition": "cope", "gap": brace.gap}})


def no_overlap(frame, what):
    threads, others = frame.overlaps()
    check(not threads and not others, f"{what}: {others}")


def check_single(server, name, main, brace, larger=None):
    """One brace on a main tube, and again with other diameters."""
    frame = Frame(server)
    main_part = frame.section(main.sketch())
    brace_part = frame.section(brace.tube.sketch())
    (main_member,) = frame.members(main_part, [([-300, 0, 0], [300, 0, 0])])
    (member,) = frame.members(brace_part, [brace.line()])
    cope(frame, member, brace)
    check_brace(frame, member, main_member, brace, main, name)
    if not (main.square and brace.tube.square):
        check_template(frame, member, brace, main, name)
    no_overlap(frame, name)
    if larger:
        main, brace.tube = larger
        for part, tube in ((main_part, main), (brace_part, brace.tube)):
            frame.run({"cmd": "edit_feature", "uid": part["section"]["sketch"], "def": tube.sketch()})
        what = f"{name}, larger"
        check_brace(frame, member, main_member, brace, main, what)
        check_template(frame, member, brace, main, what)
        no_overlap(frame, what)
    print(f"ok   {name}: gap {brace.gap} mm, volume, template, Cut List" + (", other diameters" if larger else ""))
    return frame, member


def check_sheet(frame, member, work):
    """The template on a cut sheet and in its files."""
    body = frame.bodies()[member]["body"]
    flat = frame.ask({"query": "cope_template", "component": member, "end": "a"})
    sheet = frame.run({"cmd": "add_cut_sheet", "width": 400, "height": 300,
                       "bodies": [{"body": body, "coped": "a"}]})["drawing"]
    part = frame.ask({"query": "cut_sheet", "drawing": sheet})["parts"][0]
    close(part["size"][0], flat["around"], "the sheet's template: its width", NEAR)
    # 20 mm of the tube behind the cut.
    close(part["size"][1], flat["height"] + 20, "the sheet's template: its height", NEAR)
    check(part["body_name"].endswith("(end A)"), f"the sheet's template: {part['body_name']}")
    for kind in ("dxf", "svg"):
        path = os.path.join(work, f"template.{kind}")
        answer = frame.server.tool("model_export", {"document": frame.document, "path": f"template.{kind}",
                                                    "format": kind, "cut_sheet": sheet, "labels": True,
                                                    "overwrite": True})
        check(os.path.getsize(path) > 500, f"{kind}: {answer}")
        with open(path, encoding="utf-8", errors="replace") as f:
            text = f.read()
        check(re.search(r"\(end A\)", text), f"{kind}: the member's name is not in the file")
    print("ok   the template on a cut sheet, DXF and SVG")


def check_node(server):
    """Two braces at one point of the main tube."""
    main = Tube(30, 3)
    tube = Tube(20, 2)
    braces = [Brace(tube, 60, gap=1.0), Brace(tube, 120, gap=1.0)]
    frame = Frame(server)
    main_part = frame.section(main.sketch())
    part = frame.section(tube.sketch())
    (main_member,) = frame.members(main_part, [([-300, 0, 0], [300, 0, 0])])
    members = frame.members(part, [b.line() for b in braces])
    # The last first: the frame's order decides, not the order of the copes.
    for member, brace in reversed(list(zip(members, braces))):
        cope(frame, member, brace)
    for index, (member, brace) in enumerate(zip(members, braces)):
        check_brace(frame, member, main_member, brace, main, f"brace {index + 1} of two", alone=index == 0)
    bodies = frame.bodies()
    close(frame.distance(bodies[members[0]], bodies[members[1]]), 1.0, "between the two braces", NEAR)
    copes = {p["component"]: p["copes"]["a"]["to"] for p in frame.ask({"query": "build_parts"})["parts"]
             if p["component"] in members}
    check(copes == {members[0]: [main_member], members[1]: [main_member, members[0]]}, f"cut to: {copes}")
    no_overlap(frame, "two braces")
    print("ok   two braces at one point: the second cut to the first, 1 mm between all three")


def upright_beam(server, width, depth, flange, web):
    """A frame with a beam along X, its web upright: the section's sketch the
    way round that makes it so."""
    for across in (False, True):
        frame = Frame(server)
        part = frame.section(beam_section(width, depth, flange, web, across))
        (main_member,) = frame.members(part, [([-300, 0, 0], [300, 0, 0])])
        box = frame.bodies()[main_member]["bbox"]
        if abs(box["max"][2] - box["min"][2] - depth) < NEAR:
            return frame, part, main_member
    return fail("no beam along X stands upright")


def check_beams(server):
    """A beam square to a beam of the same section (mitcad#8029): its flanges
    end at the other's flanges, its web between them reaches the web."""
    width, depth, flange, web = 60.0, 100.0, 8.0, 6.0
    for gap in (0.0, 1.5):
        what = f"beam on beam, gap {gap} mm"
        frame, part, main_member = upright_beam(server, width, depth, flange, web)
        (member,) = frame.members(part, [([0, 0, 0], [0, LENGTH, 0])])
        frame.run({"cmd": "build_edit", "component": member,
                   "joint": {"end": "a", "condition": "cope", "gap": gap}})
        bodies = frame.bodies()
        body, other = bodies[member], bodies[main_member]
        box = body["bbox"]
        close(box["max"][2] - box["min"][2], depth, f"{what}: its web is upright too", NEAR)
        # From the main beam's middle to where the web and the flanges begin.
        to_web, to_flange = web / 2 + gap, width / 2 + gap
        ends = [f["origin"][1] for f in frame.faces(body, "plane") if abs(abs(f["normal"][1]) - 1) < 1e-6]
        check(ends, f"{what}: no face of the cut")
        close(min(ends), to_web, f"{what}: the web's end", NEAR)
        check(any(abs(y - to_flange) <= NEAR for y in ends), f"{what}: the flanges' ends: {sorted(ends)}")
        close(frame.distance(body, other), gap, f"{what}: the gap", NEAR)
        # The web's edges beside the other's flanges end with the flanges.
        inner = depth - 2 * flange - 2 * gap
        expected = (2 * width * flange * (LENGTH - to_flange)
                    + web * inner * (LENGTH - to_web) + web * 2 * gap * (LENGTH - to_flange))
        close(body["volume"], expected, f"{what}: volume", VOLUME * expected)
        row = frame.cut_row(member)
        close(row["length"], LENGTH - to_web, f"{what}: the length to saw", NEAR)
        close(row["coped"]["a"], math.pi / 2, f"{what}: the angle", 1e-6)
        no_overlap(frame, what)
    print("ok   a beam on a beam: web to web, with and without a gap, volume, Cut List")


def check_short(server):
    """An end short of the main tube."""
    frame = Frame(server)
    part = frame.section(round_section(20, 2))
    _, member = frame.members(part, [([-300, 0, 0], [300, 0, 0]), ([0, 0, 60], [0, 0, 400])])
    frame.refused({"cmd": "build_edit", "component": member, "joint": {"end": "a", "condition": "cope"}},
                  "comes to no other member")
    print("ok   an end short of the tube refused in words")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    work = os.path.abspath(args.work)
    with TimedServer(os.path.abspath(args.cli), work, timeout=TIMEOUT) as server:
        server.part("round on round, 90 degrees")
        check_single(server, "round on round, 90 degrees", Tube(30, 3), Brace(Tube(20, 2), 90),
                     larger=(Tube(35, 3), Tube(22, 2.5)))
        server.part("round on round, 45 degrees")
        frame, member = check_single(server, "round on round, 45 degrees", Tube(30, 3),
                                     Brace(Tube(20, 2), 45, gap=1.5), larger=(Tube(33, 3), Tube(21, 2)))
        server.part("the template on a cut sheet")
        check_sheet(frame, member, work)
        server.part("round on round, 60 degrees")
        check_single(server, "round on round, 60 degrees, 7 mm beside the axis", Tube(30, 3),
                     Brace(Tube(20, 2), 60, beside=7, gap=0.5), larger=(Tube(35, 3), Tube(18, 2)))
        server.part("round on square")
        check_single(server, "round on square, 45 degrees", Tube(30, 4, square=True), Brace(Tube(20, 2), 45, gap=1.0))
        server.part("square on round")
        check_single(server, "square on round, 60 degrees", Tube(30, 3), Brace(Tube(20, 3, square=True), 60))
        server.part("two braces at one point")
        check_node(server)
        server.part("a beam on a beam")
        check_beams(server)
        server.part("an end short of the tube")
        check_short(server)


if __name__ == "__main__":
    main()
