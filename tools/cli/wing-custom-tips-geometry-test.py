#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Guided wingtips, winglets and transitions between panels with the real
kernel (mitcad#7785).

    python3 wing-custom-tips-geometry-test.py --cli <mitcad-cli> \
        --work <folder> [--case guided|meeting|transitions|upright|canted|reference]

On a wing of one section all along, 0012 with a chord of 100 mm, the volumes
are the section's area (wing_shapes.py, from the airfoil's formulas) times
what the definitions of docs/wings.md give by hand:

- `guided`: between two lines the chord goes evenly from 100 to 60 mm; lines
  that cross are refused in words, and the wing is back after an undo;
- `meeting`: between two quarters of a circle that meet, the chords are the
  circle's; the wing ends in their point;
- `transitions`: a break is an edge, a tangent transition has one tangent
  plane there, a smooth one the same curvature too; none changes the volume,
  because the sections stay as large and as far apart;
- `upright`: a winglet straight up has the volume of its length along the
  middle line, and its lengths are those of the bend, integrated here;
- `canted`: up and down, on both halves, as bodies of their own.

`reference` has a winglet with all of its values on the reference wing of
three panels, swept, tapered and twisted, both halves in one body.

Each body is a valid closed solid in which `check_geometry` finds nothing,
faces that cross each other looked for.
"""

import argparse
import math

from reported_designs import check
from wing_shapes import (Panel, Station, Steps, Wing, check_near, check_sound, naca, reference_definition,
                         reference_wing, run_cases)

CHORD = 100.0
SPAN = 100.0
AREA = Wing([Station(1.0, "0012"), Station(1.0, "0012")], [Panel(1.0)]).area(0.0)
PRISM = AREA * CHORD ** 2 * SPAN
LENGTH = 1e-3  # mm that a length told may differ by
SURFACES = ("E{F1:upper|F1:wingtip_upper}", "E{F1:lower|F1:wingtip_lower}")


def wing(**fields):
    made = {"type": "wing", "plane": "xy", "root_chord": CHORD, "root_profile": naca("0012"),
            "sections": [{"id": "p1", "span": SPAN, "chord": CHORD}], "operation": "new_body"}
    made.update(fields)
    return made


def sketched(s, uid, mode, *points):
    """A sketch with one curve in the plane of the wing's chords, whose second
    axis goes against the span. A point is how far aft and how far outwards."""
    s.cmd("sketch.create", plane="xz")
    at = [[x, -z] for x, z in points]
    if mode == "line":
        s.cmd("sketch.add_line", sketch=uid, start=at[0], end=at[1])
    else:
        s.cmd("sketch.arc", sketch=uid, mode="three_point", start=at[0], through=at[1], end=at[2])


def guided(leading, trailing, curve="c1"):
    return {"type": "guided", "leading_guide": {"sketch": leading, "curves": [curve]},
            "trailing_guide": {"sketch": trailing, "curves": [curve]}}


def met(s, key, body, edges=None):
    asked = {"body": body, "edges": list(edges)} if edges else {"body": body}
    s.query(key, "edge_continuity", bodies=[asked], samples=24, gap=1e-3, angle=0.1)


def check_met(answer, what, classes=None):
    """No gap along an edge, and of the named edges the classes asked for."""
    check(answer["worst"]["gap"] <= 1e-3 and answer["counts"]["none"] == 0,
          f"{what}: its faces lie {answer['worst']['gap']} mm apart along an edge")
    if classes:
        found = [(e["class"], e["angle"], e["curvature_percent"]) for e in answer["edges"]]
        check(len(found) == 2 and all(f[0] in classes for f in found),
              f"{what}: its edges are {found} (class, angle, curvature), not {classes}")


def guided_case(cli, work):
    s = Steps()
    sketched(s, "F1", "line", (-25, 100), (5, 140))
    sketched(s, "F2", "line", (75, 100), (65, 140))
    # A trailing edge that goes over to the other side.
    sketched(s, "F3", "line", (75, 100), (0, 140))
    s.add(wing(wingtip=guided("F1", "F2")))
    s.good("F4")
    whole = PRISM + AREA * 40 * (100 ** 2 + 100 * 60 + 60 ** 2) / 3
    s.volume("F4.b0", whole, has_face="F4:tip")
    s.sound("checked", ["F4.b0"])
    met(s, "met", "F4.b0")
    s.query("info", "wing_info", uid="F4")
    s.edit("F4", wing(wingtip=guided("F1", "F3")))
    s.expect(feature="F4", status="error", error_contains="guide curves cross")
    s.undo()
    s.good("F4")
    s.volume("F4.b0", whole)
    a = s.run(cli, work, "guided")
    check_sound(a["checked"], 1, "guided")
    check_met(a["met"], "guided")
    check_near(a["info"]["half_span_with_tip"], 140, LENGTH, "the guided wingtip's reach")


def meeting_case(cli, work):
    s, r = Steps(), 50 / math.sqrt(2)
    sketched(s, "F1", "arc", (-25, 100), (25 - r, 100 + r), (25, 150))
    sketched(s, "F2", "arc", (75, 100), (25 + r, 100 + r), (25, 150))
    s.add(wing(wingtip={**guided("F1", "F2"), "separate_body": True}))
    s.good("F3")
    s.volume("F3.b0", PRISM)
    # The chords' squares, 4 (50² - h²), along the 50 mm.
    s.volume("F3.b499000", AREA * 4 * (50 ** 3 - 50 ** 3 / 3), 3e-4, no_face="F3:tip")
    s.sound("checked", ["F3.b0", "F3.b499000"])
    met(s, "met", "F3.b499000")
    s.query("info", "wing_info", uid="F3")
    a = s.run(cli, work, "meeting")
    check_sound(a["checked"], 2, "guides that meet")
    check_met(a["met"], "guides that meet")
    check_near(a["info"]["half_span_with_tip"], 150, LENGTH, "the point where the guides meet")


def transitions_case(cli, work):
    s = Steps()
    edges = ("E{F1:upper|F1:upper(p2)}", "E{F1:lower|F1:lower(p2)}")
    expected = {"break": ("g0",), "tangent": ("g1",), "smooth": ("g2",)}
    for i, transition in enumerate(expected):
        made = wing(sections=[{"id": "p1", "span": 200, "chord": CHORD, "transition": transition},
                              {"id": "p2", "span": 200, "chord": CHORD, "dihedral_angle": "10 deg"}])
        s.add(made) if i == 0 else s.edit("F1", made)
        s.good("F1")
        s.volume("F1.b0", 4 * PRISM)
        s.sound(f"checked {transition}", ["F1.b0"])
        met(s, transition, "F1.b0", edges)
    a = s.run(cli, work, "transitions")
    for transition, classes in expected.items():
        check_sound(a[f"checked {transition}"], 1, transition)
        check_met(a[transition], transition, classes)


def lengths(height, cant, radius):
    """The bend's length and how far the winglet goes outwards and up: along
    the bend the direction turns by 3t² - 2t³ of the cant."""
    turn = math.radians(cant)
    bend, n = 1.5 * abs(turn) * radius, 2000

    def way(t):
        return turn * t * t * (3 - 2 * t)
    middle = [way((i + 0.5) / n) for i in range(n)]
    return (bend, sum(map(math.cos, middle)) * bend / n + (height - bend) * math.cos(turn),
            sum(map(math.sin, middle)) * bend / n + (height - bend) * math.sin(turn))


def check_lengths(winglet, expected, what):
    bend, out, up = expected
    check_near(winglet["developed_length"], 80, LENGTH, f"{what}: its length")
    check_near(winglet["junction_length"], bend, LENGTH, f"{what}: its bend")
    check_near(winglet["projected_span"], out, LENGTH, f"{what}: how far out it goes")
    check_near(winglet["projected_height"], up, LENGTH, f"{what}: how far up it goes")


def winglet(cant, **fields):
    return {"type": "winglet", "height": 80, "cant_angle": f"{cant} deg", "sweep_angle": 0, "chord": CHORD,
            "junction_radius": 20, **fields}


def upright_case(cli, work):
    s, expected = Steps(), lengths(80, 90, 20)
    s.add(wing(wingtip=winglet(90)))
    s.good("F1")
    s.volume("F1.b0", PRISM * 1.8)
    # Its end lies flat at the height it is told to have.
    s.expect(body="F1.b0", max=[None, round(expected[2], 5), None], tolerance=1e-3)
    s.sound("checked", ["F1.b0"])
    met(s, "met", "F1.b0", SURFACES)
    s.query("info", "wing_info", uid="F1")
    a = s.run(cli, work, "upright")
    check_sound(a["checked"], 1, "upright")
    check_met(a["met"], "upright", ("g1", "g2"))
    check_lengths(a["info"]["winglet"], expected, "upright")
    check_near(a["info"]["developed_half_span"], 180, LENGTH, "the half span along the wing")


def canted_case(cli, work):
    s, cants = Steps(), (60, -75)
    bodies = ["F1.b0", "F1.b499000", "F1.b999000"]
    for i, cant in enumerate(cants):
        # A sweep moves the sections in their own planes.
        made = wing(wingtip=winglet(cant, sweep_angle="25 deg", separate_body=True), symmetry="both")
        s.add(made) if i == 0 else s.edit("F1", made)
        s.good("F1")
        s.volume("F1.b0", 2 * PRISM)
        for body in bodies[1:]:
            s.volume(body, PRISM * 0.8)
        s.sound(f"checked {cant}", bodies)
        s.query(f"info {cant}", "wing_info", uid="F1")
    a = s.run(cli, work, "canted")
    for cant in cants:
        what = f"canted {cant} degrees"
        check_sound(a[f"checked {cant}"], 3, what)
        for key, side in (("winglet", 1), ("mirrored_winglet", -1)):
            told = a[f"info {cant}"][key]
            check_lengths(told, lengths(80, cant, 20), f"{what}, {key}")
            turn = math.radians(cant)
            for value, along in zip(told["stations"][-1]["normal"], (0, math.sin(turn), side * math.cos(turn))):
                check_near(value, along, 1e-9, f"{what}, {key}: where its last section looks")


def reference_case(cli, work):
    s, plain = Steps(), reference_wing()
    tip = {"type": "winglet", "height": "120 mm", "cant_angle": "78 deg", "sweep_angle": "35 deg",
           "toe_angle": "-1 deg", "chord": "70 mm", "twist_angle": "-2 deg", "junction_radius": "25 mm",
           "profile": naca("2408")}
    s.add(reference_definition(wingtip=tip, symmetry="both"))
    s.good("F1")
    s.sound("checked", ["F1.b0"])
    names = [e.replace("upper|", "upper(p3)|").replace("lower|", "lower(p3)|") for e in SURFACES]
    met(s, "met", "F1.b0", names)
    met(s, "all", "F1.b0")
    s.query("info", "wing_info", uid="F1")
    a = s.run(cli, work, "reference")
    check_sound(a["checked"], 1, "reference")
    check_met(a["met"], "reference", ("g1", "g2"))
    check_met(a["all"], "reference")
    info = a["info"]
    check_near(info["half_span"], plain.half_span, LENGTH, "the reference's half span")
    along = sum(p.span / math.cos(math.radians(p.dihedral)) for p in plain.panels)
    check_near(info["developed_half_span"], along + 120, LENGTH, "the reference's half span along it")
    end = info["winglet"]["stations"][-1]
    check_near(end["chord"], 70, LENGTH, "the reference's winglet's end")
    check_near(math.degrees(end["incidence_angle"]), -3, 1e-9, "the reference's winglet's twist and toe")


def main():
    cases = {name[:-len("_case")]: case for name, case in globals().items() if name.endswith("_case")}
    for name, case in cases.items():
        case.__name__ = name
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", choices=tuple(cases))
    run_cases(cases.values(), parser.parse_args())


if __name__ == "__main__":
    main()
