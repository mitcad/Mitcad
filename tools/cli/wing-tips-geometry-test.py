#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Every wingtip on tapered, swept and twisted panels with the real kernel
(mitcad#7196).

    python3 wing-tips-geometry-test.py --cli <mitcad-cli> --work <folder> \
        --edge standard|sharp [--case panel|reference|arc]

`cli.wing_tips` has each tip on a constant symmetric panel. Here each of the
six stands on a symmetric panel (0012 to 0010) with the tip's default values
and on a cambered one (2415 to 4412) with others, with the trailing edge the
airfoils have or with a sharp one. Of each wing:

- it is one solid body of the volume that tools/wing-tips-reference.py works
  out from docs/wings.md's definitions, without MitCad's code;
- `check_geometry`, with faces that cross each other looked for, finds
  nothing: no slit, no gap, no sliver, as the wings of mitcad#7061 and
  mitcad#7125 are held to;
- its faces meet along every edge, and it reaches as far as the tip's values
  say;
- a rounded and an elliptical tip leave the panel along its own surface.

With the airfoils' own trailing edge the same is asked of the six on the
ticket's reference wing, three panels with other sweeps, dihedrals, airfoils
and incidences (`reference`), and of the ones that go on from the panel's
surface on the same wing with an elliptical chord in its outer panel, as
bodies of their own (`arc`). Those volumes wing_shapes.py works out as the
test runs, from the airfoils' formulas and docs/wings.md's definitions.
"""

import argparse
import json
import os

from reported_designs import check, load, timed_run
from wing_shapes import NARROWS, Steps, again, check_near, check_sound, reference_definition, reference_wing

# A volume's share it may differ by: the airfoils are drawn within 0.001 mm of
# their formulas, which is less than 1e-4 of these volumes. The reference's own
# error is below 1e-5 of them.
VOLUME = 1e-4
GAP = 1e-3  # mm between two faces along their edge
ANGLE = 0.1  # degrees between them where the tip goes on tangent
REACH = 0.01  # mm

SPAN = 100.0


def naca(code):
    return {"type": "naca_four_digit", "camber_ratio": int(code[0]) / 100,
            "camber_position_ratio": int(code[1]) / 10, "thickness_ratio": int(code[2:]) / 100}


SYMMETRIC, CAMBERED = ("0012", "0010"), ("2415", "4412")
# airfoils, tip, how far it reaches past the span (mm), the whole volume with
# the standard and with the sharp trailing edge (mm^3).
WINGS = [
    (SYMMETRIC, {"type": "flat"}, 0.0, 139756.9, 138900.1),
    (SYMMETRIC, {"type": "beveled"}, 12.0, 147991.1, 147083.7),
    (SYMMETRIC, {"type": "rounded"}, 6.0017, 143433.3, 142557.2),
    (SYMMETRIC, {"type": "elliptical"}, 30.0, 157867.9, 156900.1),
    (SYMMETRIC, {"type": "raked"}, 30.0, 157021.0, 156058.3),
    (SYMMETRIC, {"type": "pointed"}, 60.0, 159487.3, 158509.5),
    (CAMBERED, {"type": "flat"}, 0.0, 172311.3, 171254.1),
    (CAMBERED, {"type": "beveled", "extension": 15, "rotation_angle": "-20 deg"},
     15.0, 186404.3, 185257.2),
    (CAMBERED, {"type": "rounded", "extension": 14}, 14.0, 182378.1, 181269.3),
    # Where the end point lies moves the slices and changes no volume.
    (CAMBERED, {"type": "elliptical", "extension": 40, "termination_ratio": "70 %",
                "offset": 5, "height": 4}, 40.0, 200303.8, 199074.7),
    (CAMBERED, {"type": "pointed", "extension": 50, "termination_ratio": "30 %",
                "offset": 10, "height": -5}, 50.0, 192110.6, 190931.9),
]
# The raked tip of the cambered panel: with round corners on the one, with an
# end that is turned on the other.
RAKED = {"type": "raked", "extension": 35, "sweep_angle": "30 deg", "chord_ratio": "60 %",
         "height": 3}
STANDARD_RAKED = ({**RAKED, "leading_edge_radius": 10, "trailing_edge_radius": 6}, 199415.5)
SHARP_RAKED = ({**RAKED, "rotation_angle": "-3 deg"}, 198240.7)
# The edges where a tip that is tangent to the panel meets it.
TANGENT = {
    "rounded": ["E{%s:upper|%s:wingtip_side}", "E{%s:lower|%s:wingtip_side}"],
    "elliptical": ["E{%s:upper|%s:wingtip_upper}", "E{%s:lower|%s:wingtip_lower}"],
}


def wings(edge):
    """(name, airfoils, tip, reach, volume) of each wing of the run."""
    raked, volume = STANDARD_RAKED if edge == "standard" else SHARP_RAKED
    rows = [(codes, tip, reach, standard if edge == "standard" else sharp)
            for codes, tip, reach, standard, sharp in WINGS]
    rows.append((CAMBERED, raked, 35.0, volume))
    return [(f"{codes[0]} to {codes[1]}, {tip['type']}, {edge} trailing edge", codes, tip, reach, v)
            for codes, tip, reach, v in rows]


def definition(edge, codes, tip, place):
    made = {"type": "wing", "plane": "xy", "center": [300 * (place % 4), 100 * (place // 4)],
            "span": SPAN, "root_chord": 150, "tip_chord": 120,
            "sweep_angle": "10 deg", "dihedral_angle": "4 deg",
            "incidence_angle": "1 deg", "twist_angle": "-3 deg",
            "root_profile": naca(codes[0]), "tip_profile": naca(codes[1]),
            "wingtip": tip, "operation": "new_body"}
    if edge == "sharp":
        made["trailing_edge"] = {"type": "sharp"}
    return made


def on_reference(args, name, tips, arc=None, separate=False):
    """One tip after the other at the end of the reference wing's outer
    panel, whose chord goes along `arc`."""
    wing, s = reference_wing(arc), Steps()
    plain = reference_definition()
    if arc:
        plain["sections"][2]["chord_distribution"] = {"type": "elliptical"}
    whole = ["F1.b0"]
    for i, tip in enumerate(tips):
        made = dict(tip, separate_body=True) if separate else tip
        s.add(dict(plain, wingtip=made)) if i == 0 else s.edit("F1", again(plain, wingtip=made))
        s.good("F1")
        if separate:
            whole = ["F1.b0", "F1.b499000"]
            s.volume("F1.b0", wing.volume(), has_face="F1:end(p3)")
            # A rounded tip's reference is a mesh of flat faces.
            s.volume("F1.b499000", wing.tip_volume(tip), 5e-4 if tip["type"] == "rounded" else VOLUME,
                     has_face="F1:wingtip_base")
        else:
            s.volume("F1.b0", wing.volume() + wing.tip_volume(tip))
        s.sound(f"checked{i}", whole)
        s.query(f"met{i}", "edge_continuity", bodies=[{"body": body} for body in whole], gap=GAP, angle=ANGLE)
        s.query(f"info{i}", "wing_info", uid="F1")
        # The outer panel is the third.
        edges = [e.replace("upper|", "upper(p3)|").replace("lower|", "lower(p3)|") % ("F1", "F1")
                 for e in TANGENT.get(tip["type"], [])]
        if edges and not separate:
            s.query(f"smooth{i}", "edge_continuity", bodies=[{"body": "F1.b0", "edges": edges}], samples=40,
                    gap=GAP, angle=ANGLE)
    a = s.run(args.cli, os.path.abspath(args.work), name)
    for i, tip in enumerate(tips):
        what = f"{name}, {tip['type']}"
        check_sound(a[f"checked{i}"], len(whole), what)
        met = a[f"met{i}"]
        check(met["worst"]["gap"] <= GAP and met["counts"]["none"] == 0,
              f"{what}: its faces lie {met['worst']['gap']} mm apart along an edge")
        check_near(a[f"info{i}"]["half_span_with_tip"], 1000 + wing.reach(tip), REACH, f"{what}: its reach")
        if f"smooth{i}" in a:
            classes = [e["class"] for e in a[f"smooth{i}"]["edges"]]
            check(len(classes) == 2 and set(classes) <= {"g1", "g2"}, f"{what}: not tangent to the panel: {classes}")
        print(f"{what}: gap {met['worst']['gap']:.2g} mm")


def reference(args):
    on_reference(args, "reference wing", [
        {"type": "flat"}, {"type": "beveled"}, {"type": "rounded"}, {"type": "elliptical"},
        {"type": "raked", "sweep_angle": "35 deg"}, {"type": "pointed", "extension": 40}])


def arc(args):
    """The wing's end leans in more here than with an even chord, and so do
    the lines a rounded and an elliptical tip leave it along."""
    on_reference(args, "elliptical chord", [
        {"type": "rounded"}, {"type": "elliptical"}, {"type": "raked", "sweep_angle": "35 deg"}],
                 arc=NARROWS, separate=True)
    on_reference(args, "elliptical chord, joined", [{"type": "elliptical"}], arc=NARROWS)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--edge", choices=("standard", "sharp"), required=True)
    parser.add_argument("--case", action="append", choices=("panel", "reference", "arc"))
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    cases = {"panel": panel}
    if args.edge == "standard":
        cases.update(reference=reference, arc=arc)
    for name in args.case or cases:
        cases[name](args)


def panel(args):
    """The six on a single panel."""
    asked = wings(args.edge)
    steps, places = [], []

    def ask(query):
        places.append(len(steps))
        steps.append({"query": query})

    for i, (_, codes, tip, _, volume) in enumerate(asked, 1):
        steps.append({"cmd": "add_feature", "def": definition(args.edge, codes, tip, i - 1)})
        steps.append({"expect": {"feature": f"Wing{i}", "status": "ok", "bodies": i,
                                 "body": f"F{i}.b0", "volume": volume, "tolerance": VOLUME}})
    for i, (_, _, tip, _, _) in enumerate(asked, 1):
        body = f"F{i}.b0"
        ask({"query": "check_geometry", "bodies": [body], "intersections": True})
        ask({"query": "edge_continuity", "bodies": [{"body": body}], "gap": GAP, "angle": ANGLE})
        ask({"query": "wing_info", "uid": f"F{i}"})
        edges = [name % (f"F{i}", f"F{i}") for name in TANGENT.get(tip["type"], [])]
        if edges:
            ask({"query": "edge_continuity", "bodies": [{"body": body, "edges": edges}],
                 "samples": 40, "gap": GAP, "angle": ANGLE})

    script, answered = (os.path.join(args.work, name) for name in ("script.json", "answers.json"))
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    done = timed_run(f"wingtips, {args.edge}", [args.cli, "run", script, "--answers", answered])
    check(done.returncode == 0, f"mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    answers = load(answered)
    replies = iter([answers[k] for k in places])

    wrong = []

    def expect(condition, message):
        if not condition:
            wrong.append(message)

    for name, _, tip, reach, _ in asked:
        checked, met, info = next(replies), next(replies), next(replies)
        body = checked["bodies"][0]
        expect(body["kind"] == "solid" and body["valid"], f"{name}: no valid solid: {body}")
        expect("intersections_failed" not in body, f"{name}: its faces could not be compared")
        expect(checked["findings"] == [], f"{name}: check_geometry finds "
               + json.dumps([{k: f.get(k) for k in ("kind", "faces", "edges", "at", "value")}
                             for f in checked["findings"]]))
        expect(met["worst"]["gap"] <= GAP and met["counts"]["none"] == 0,
               f"{name}: its faces lie {met['worst']['gap']} mm apart along an edge")
        half = info.get("half_span_with_tip")
        expect(half is not None and abs(half - SPAN - reach) <= REACH,
               f"{name}: reaches {half} mm, not {SPAN + reach}")
        line = f"{name}: gap {met['worst']['gap']:.2g} mm"
        if tip["type"] in TANGENT:
            smooth = next(replies)
            classes = [e["class"] for e in smooth["edges"]]
            expect(len(classes) == 2 and set(classes) <= {"g1", "g2"},
                   f"{name}: the tip is not tangent to the panel: "
                   + json.dumps([{k: e.get(k) for k in ("edge", "class", "gap", "angle")}
                                 for e in smooth["edges"]]))
            line += f", {smooth['worst']['angle']:.2g} degrees off tangent"
        print(line)
    check(not wrong, "\n".join(["", *wrong]))
    print(f"ok: {len(asked)} wings")


if __name__ == "__main__":
    main()
