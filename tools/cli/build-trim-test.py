#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Ends of several tubes trimmed to one face with the real kernel
(mitcad#8196).

Tubes along the lines of a 3D sketch, trimmed by one `build_trim`:

- six, square and round, to a plane oblique to all of them, from both sides,
  some past it and some short of it, flush and then with a gap: each tube's
  new end face lies in the plane, or the gap off it on the tube's own side,
  the other end face stays, and the volume is the section's area times the
  axis between the two (a section about its axis is cut to that at any
  angle). The Cut List's length of a round tube is its longest side;
- two to the side face of a beam that was placed after them: the solids are
  the gap apart, also after the beam's section grows, and in the design
  saved and opened again.

  python3 build-trim-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os

import test_time_scale
from steel_frames import Frame, check, close, round_section, square_section
from mcp_client import Server

TIMEOUT = test_time_scale.limit(60)
NEAR = 1e-4  # mm
VOLUME = 1e-5  # relative
SQUARE = 40 * 40 - 34 * 34
ROUND = math.pi * (20 * 20 - 18 * 18)

NORMAL = [0.8, 0.36, 0.48]
OFFSET = 400.0  # of the plane from the origin, along the normal
# Each tube: its section, its line, and the end that goes to the plane.
SKEW = [
    ("square", [0, 0, 0], [400, 0, 0], "b"),
    ("square", [0, 200, 50], [700, 200, 50], "b"),
    ("square", [0, -300, 0], [300, -100, 150], "b"),
    ("square", [1000, 0, 200], [600, 0, 200], "b"),
    ("round", [0, 400, 0], [500, 500, 100], "b"),
    ("round", [200, -200, 0], [1000, -200, 100], "a"),
]


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def unit(a, b):
    way = [y - x for x, y in zip(a, b)]
    return [x / math.dist(a, b) for x in way]


def ends_of(frame, body, normal):
    """How far from the origin along `normal` each of the body's faces across
    it lies."""
    return [dot(f["origin"], normal) for f in frame.faces(body, "plane")
            if abs(abs(dot(f["normal"], normal)) - 1) < 1e-9]


def check_tube(frame, member, tube, gap, what):
    """One tube of SKEW, trimmed with `gap`."""
    section, start, end, at = tube
    way = unit(start, end)
    fixed, free = (start, 1) if at == "b" else (end, -1)
    out = [free * x for x in way]
    # The plane on the tube's own side of it.
    lean = dot(out, NORMAL)
    wanted = OFFSET - math.copysign(gap, lean)
    axis = (wanted - dot(fixed, NORMAL)) / lean
    body = frame.bodies()[member]
    cut = ends_of(frame, body, NORMAL)
    check(len(cut) == 1, f"{what}: {len(cut)} faces along the plane")
    close(cut[0], wanted, f"{what}: the end's plane", NEAR)
    other = ends_of(frame, body, way)
    check(len(other) == 1, f"{what}: {len(other)} square ends")
    close(other[0], dot(fixed, way), f"{what}: the other end", NEAR)
    volume = (SQUARE if section == "square" else ROUND) * axis
    close(body["volume"], volume, f"{what}: volume", VOLUME * volume)
    # Half the section's width along the lean, 20 mm to 20 mm times the
    # square root of 2 for a square one, is what the long side has more.
    slope = math.tan(math.acos(abs(lean)))
    longest = frame.cut_row(member)["length"]
    if section == "round":
        close(longest, axis + 20 * slope, f"{what}: the length to saw", 1e-2)
    else:
        check(axis + 20 * slope - NEAR <= longest <= axis + 20 * math.sqrt(2) * slope + NEAR,
              f"{what}: {longest} mm to saw, {axis} mm along the axis")
    return axis


def check_skew(server):
    frame = Frame(server)
    parts = {"square": frame.section(square_section(40, 3)), "round": frame.section(round_section(20, 2))}
    members = [frame.members(parts[section], [(start, end)])[0] for section, start, end, _ in SKEW]
    plane = {"geometry": {"origin": [OFFSET * n for n in NORMAL], "normal": NORMAL}}
    for gap in (0.0, 12.0):
        done = frame.run({"cmd": "build_trim", "to": plane, "members": [{"component": m} for m in members],
                          "gap": gap})
        check([e["end"] for e in done["ends"]] == [t[3] for t in SKEW], f"the ends chosen: {done['ends']}")
        axes = [check_tube(frame, member, tube, gap, f"tube {i + 1}, gap {gap} mm")
                for i, (member, tube) in enumerate(zip(members, SKEW))]
        print(f"ok   six tubes to an oblique plane, gap {gap} mm: {', '.join(f'{a:.3f}' for a in axes)} mm")


def check_apart(frame, members, beam, gap, what):
    """The tubes end the gap off the beam, their end faces along its side."""
    bodies = frame.bodies()
    side = min(ends_of(frame, bodies[beam], [1, 0, 0]))
    for member in members:
        close(frame.distance(bodies[member], bodies[beam]), gap, f"{what}: the gap", NEAR)
        near = max(ends_of(frame, bodies[member], [1, 0, 0]))
        close(near, side - gap, f"{what}: the end's plane", NEAR)
    _, others = frame.overlaps()
    check(not others, f"{what}: {others}")
    return side


def check_beam(server):
    frame = Frame(server)
    square = frame.section(square_section(40, 3))
    tube = frame.section(round_section(20, 2))
    members = (frame.members(square, [([0, 0, 0], [400, 0, 0])])
               + frame.members(tube, [([0, -500, 0], [600, -50, 0])]))
    wide = frame.section(square_section(60, 4))
    (beam,) = frame.members(wide, [([500, -600, 0], [500, 600, 0])])
    body = frame.bodies()[beam]
    face = min((f for f in frame.faces(body, "plane") if abs(f["normal"][0]) > 0.9), key=lambda f: f["origin"][0])
    to = {"occurrence": frame.path(body), "geometry": {"body": body["body"], "face": face["names"][0]}}
    for gap in (0.0, 5.0):
        frame.run({"cmd": "build_trim", "to": to, "members": [{"component": m} for m in members], "gap": gap})
        close(check_apart(frame, members, beam, gap, f"to a beam, gap {gap} mm"), 470, "the beam's side", NEAR)
    frame.run({"cmd": "edit_feature", "uid": wide["section"]["sketch"], "def": square_section(80, 4)})
    close(check_apart(frame, members, beam, 5.0, "a wider beam"), 460, "the wider beam's side", NEAR)
    frame.save("trimmed.mitcad")
    opened = Frame(server, "trimmed.mitcad")
    check_apart(opened, members, beam, 5.0, "opened again")
    opened.run({"cmd": "edit_feature", "uid": wide["section"]["sketch"], "def": square_section(50, 4)})
    close(check_apart(opened, members, beam, 5.0, "opened again, a narrower beam"), 475, "its side", NEAR)
    print("ok   two tubes to a beam placed after them: the gap kept with other sections and in the saved design")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    with Server(os.path.abspath(args.cli), os.path.abspath(args.work), timeout=TIMEOUT) as server:
        check_skew(server)
        check_beam(server)


if __name__ == "__main__":
    main()
