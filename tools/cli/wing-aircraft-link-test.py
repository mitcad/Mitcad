# SPDX-License-Identifier: MIT
"""An aircraft study linked to a Wing Structure (mitcad#7785, D8) with the
real kernel, on the design of wing_parts.py: open ribs and spars with an
aileron and a flap, and a tailplane that is a Wing of its own.

- `halves`: the stations and the control surfaces the study reads are the
  design's, worked out by wing_shapes.py; the same linked to the Wing itself,
  and with a wingtip, which is told as an approximation. One half counted twice
  and both halves modelled are the same aircraft: shape, mass, center of
  gravity and inertia. One half that is not counted twice weighs half and says
  so. The mass is that of the bodies, each once, without the wing.
- `changes`: a material alone changes mass, balance and Test Flight and no
  station; a control surface and the shape change what they are. Each makes the
  solved results out of date, taking it back makes them current again, and a new
  solve takes the changed aircraft.
- `formulas`: the wing's values in parameters against their definitions, a
  later box that uses them, which follows a material and a chord; the wing
  itself and the parameter's own value cannot use them. Two structures in one
  wing differ in mass and balance alone.

  python3 wing-aircraft-link-test.py --cli <mitcad-cli> --work <folder> [--case NAME]
"""

import argparse
import math

from reported_designs import check
from wing_parts import DIHEDRALS, RIBS, SPANS, rib, set_value, structure_definition, volumes, wing, wing_definition
from wing_shapes import Steps, again, check_near, naca, run_cases, simpson

HINGES = {"count": 2, "width": 12, "leaf": 8, "thickness": 0.6, "pin_diameter": 1, "clearance": 0.15}
STUDY = "Aircraft1"
TAIL = "F3.b0"
BATTERY = {"name": "Battery", "mass": 0.35, "at": [-70, 0, 0]}
# Shares of the panels' spans.
AILERON, FLAP = (1, 0.2, 0.9, 0.75), (0, 0.1, 0.6, 0.7)
BALSA, PLYWOOD = 0.16, 0.68


def control(number, kind, place, hinge):
    panel, start, end, _ = place
    return {"id": f"c{number}", "kind": kind, "start": {"panel": f"p{panel + 1}", "at_ratio": f"{100 * start} %"},
            "end": {"panel": f"p{panel + 1}", "at_ratio": f"{100 * end} %"}, "hinge_ratio": hinge, "gap": 1,
            "end_clearance": 2, "up_angle": "20 deg", "down_angle": "20 deg", "hinges": HINGES,
            "material": "wood_balsa", "hinge_material": "steel"}


CONTROLS = [control(1, "aileron", AILERON, "HingePlace = 75 %"), control(2, "flap", FLAP, "70 %")]


def aircraft(link="F2", mirror=True):
    surface = {"name": "Wing", "role": "wing", "wing": link}
    if mirror:
        surface["mirror"] = True
    return {"surfaces": [surface, {"name": "Tailplane", "role": "tailplane", "wing": "F3"}],
            "controls": [{"name": "Elevator", "kind": "elevator", "surface": "Tailplane",
                          "from": 0, "to": 1, "hinge": 0.7}],
            "added_masses": [BATTERY], "speed": 10}


def design(symmetry, mirror):
    """The wing, its structure, the tailplane and the study. Without a rib at
    the root, of which both halves have one and a half counted twice two, the
    two are the same."""
    s = Steps()
    s.add(wing_definition(symmetry=symmetry))
    structure = structure_definition(controls=CONTROLS, overrides=[])
    structure["ribs"][0]["exclude"] = ["root"]
    s.add(structure)
    s.add({"type": "wing", "plane": {"type": "fixed", "origin": [600, 40, 0], "normal": [0, 0, 1],
                                     "x_axis": [1, 0, 0]},
           "root_chord": 100, "root_profile": naca("0009"), "symmetry": "both",
           "sections": [{"id": "p1", "span": 200, "chord": 100, "profile": naca("0009")}],
           "operation": "new_body"})
    for uid in ("F1", "F2", "F3"):
        s.good(uid)
    s.cmd("set_body_material", uid=TAIL, material="wood_balsa")
    s.cmd("add_simulation_study", kind="aerodynamics", bodies=[TAIL], aerodynamics=aircraft(mirror=mirror),
          flight={"speed": 10})
    return s


def surfaces(s, key):
    s.query(key, "simulation_surfaces", study=STUDY)


def named(rows, name):
    found = [row for row in rows if row["name"] == name]
    check(len(found) == 1, f"{len(found)} are named {name}: {[row['name'] for row in rows]}")
    return found[0]


def wing_of(answer):
    return named(answer["surfaces"], "Wing")


def notes_of(answer):
    return " ".join(wing_of(answer)["notes"])


def place_of(station):
    """Along the span from the root, to a micrometer."""
    return round(abs(station["leading_edge"][2]), 3)


def check_stations(answer, shape, what):
    """Every station is the design's section at its place along the span. The
    study looks square to the span as it rises: a section is thinner, less bent
    and less turned by the cosine of the dihedral, and where two panels meet by
    one between theirs."""
    stations = wing_of(answer)["stations"]
    places = [place_of(station) for station in stations]
    for i, station in enumerate(stations):
        (x, y, _), z = station["leading_edge"], places[i]
        if z > shape.half_span + 0.01:
            continue  # the wingtip's
        beside = [min(places[k], shape.half_span) for k in (max(i - 1, 0), min(i + 1, len(places) - 1))]
        leans = sorted(math.cos(math.radians(DIHEDRALS[shape.where(at)[0]]))
                       for at in (beside[0] + 0.01, beside[1] - 0.01))

        def seen(key, wanted, within, z=z, leans=leans, station=station):
            low, high = sorted(wanted * lean for lean in leans)
            check(low - within <= station[key] <= high + within,
                  f"{what}: the {key} at {z:.1f} mm is {station[key]:.5f}, not from {low:.5f} to {high:.5f}")
        nose = shape.on_chord(z, 0.0)
        check_near(math.dist((x, y), nose), 0.0, 0.05, f"{what}: the nose at {z:.1f} mm")
        check_near(station["chord"], shape.chord(z), 0.05, f"{what}: the chord at {z:.1f} mm")
        # At the end of a control surface the turn is between the stations'
        # beside it. Sections alike within a thousandth of the chord are one.
        seen("twist", shape.angle(z), 0.002 if z in shape.z else 0.05)
        seen("thickness", 0.12, 0.0011)
        seen("camber", 0.02, 0.0004)
    for wanted in shape.z:
        check(min(abs(z - wanted) for z in places) < 0.01, f"{what}: no station at {wanted} mm of {places}")


def check_controls(answer, hinge, what):
    """Along the wing, as the shares of the way over both panels."""
    ways = [span / math.cos(math.radians(up)) for span, up in zip(SPANS, DIHEDRALS)]
    for name, kind, (panel, start, end, _), place in (("Aileron", "aileron", AILERON, hinge),
                                                      ("Flap", "flap", FLAP, FLAP[3])):
        found = named(answer["controls"], name)
        check((found["kind"], found["surface"]) == (kind, "Wing"), f"{what}: {found}")
        for key, share in (("from", start), ("to", end)):
            check_near(found[key], (sum(ways[:panel]) + share * ways[panel]) / sum(ways), 0.002,
                       f"{what}: {name} {key}")
        check_near(found["hinge"], place, 1e-6, f"{what}: the hinge of {name}")


def check_same(one, other, within, what):
    """Two answers alike in every number."""
    if isinstance(one, dict) and isinstance(other, dict):
        check(one.keys() == other.keys(), f"{what}: {one.keys()} and {other.keys()}")
        for key in one:
            check_same(one[key], other[key], within, f"{what}.{key}")
    elif isinstance(one, list) and isinstance(other, list):
        check(len(one) == len(other), f"{what}: {len(one)} and {len(other)}")
        for i, (a, b) in enumerate(zip(one, other)):
            check_same(a, b, within, f"{what}[{i}]")
    elif isinstance(one, float) or isinstance(other, float):
        check_near(one, other, within, what)
    else:
        check(one == other, f"{what}: {one} and {other}")


def halves(cli, work):
    shape = wing()
    s = design("half", True)
    surfaces(s, "linked")
    s.query("check", "simulation_check", study=STUDY)
    s.query("weighed", "properties")
    s.query("tail", "properties", bodies=[TAIL])
    s.cmd("edit_simulation_study", name=STUDY, aerodynamics=aircraft(mirror=False))
    surfaces(s, "alone")
    s.cmd("edit_simulation_study", name=STUDY, aerodynamics=aircraft("Wing1"))
    surfaces(s, "direct")
    s.undo(2)
    # A shape past the last section is told, not passed over.
    s.edit("F1", again(wing_definition(), wingtip={"type": "elliptical", "extension": 40}))
    surfaces(s, "tipped")
    s.undo()
    half = s.run(cli, work, "half")

    linked = half["linked"]
    check(half["check"]["ready"], f"the study is not ready: {half['check']['problems']}")
    check(wing_of(linked)["linked"]["feature"] == "F2", f"what the wing is linked to: {wing_of(linked)['linked']}")
    check_stations(linked, shape, "linked to the structure")
    check_controls(linked, AILERON[3], "linked to the structure")
    # The outer shape is the same without its open ribs; it weighs nothing. It
    # has no control surfaces, and so none of the stations at their ends.
    direct = wing_of(half["direct"])["stations"]
    places = [place_of(one) for one in direct]
    check({*shape.z} <= {*places}, f"the wing itself has stations at {places}")
    check_same([one for one in wing_of(linked)["stations"] if place_of(one) in places], direct, 1e-6, "the wing itself")
    check("weighs nothing" in notes_of(half["direct"]), f"a reference wing linked: {notes_of(half['direct'])}")
    check([c["name"] for c in half["direct"]["controls"]] == ["Elevator"], "a Wing has no control surfaces")
    check_stations(half["tipped"], shape, "with a wingtip")
    check("wingtip counts by its outline" in notes_of(half["tipped"]), f"the wingtip: {notes_of(half['tipped'])}")
    check("wingtip" not in notes_of(linked), f"a flat end: {notes_of(linked)}")

    tail = half["tail"]["total"]["mass"]
    structure = half["weighed"]["total"]["mass"] - tail
    rest = tail + BATTERY["mass"]
    check_near(linked["balance"]["mass"], 2 * structure + rest, 1e-6, "the mass of a half counted twice")
    check_near(half["alone"]["balance"]["mass"], structure + rest, 1e-6, "the mass of a half")
    check("only one half" in notes_of(half["alone"]), f"a half: {notes_of(half['alone'])}")

    s = design("both", False)
    surfaces(s, "linked")
    s.query("weighed", "properties")
    whole = s.run(cli, work, "whole")
    check_stations(whole["linked"], shape, "both halves")
    check_controls(whole["linked"], AILERON[3], "both halves")
    check_same(wing_of(whole["linked"])["stations"], wing_of(linked)["stations"], 1e-6, "both halves and one")
    check_near(whole["linked"]["balance"]["mass"], whole["weighed"]["total"]["mass"] + BATTERY["mass"], 1e-6,
               "the mass of both halves")
    one, both = linked["balance"], whole["linked"]["balance"]
    check_near(both["mass"], one["mass"], 1e-5, "both halves weigh what one counted twice does")
    check_same(both["center_of_gravity"], one["center_of_gravity"], 0.02, "the center of gravity")
    check_near(both["center_of_gravity"][2], 0.0, 0.02, "the center of gravity lies in the middle")
    check_same(both["inertia"], one["inertia"], 1e-4, "the inertia")


def changes(cli, work):
    s = design("half", True)

    def look(key):
        surfaces(s, key)
        s.query(f"{key} results", "simulation_results", study=STUDY)
        s.query(f"{key} flight", "simulation_flight_modes", study=STUDY)

    s.cmd("solve_simulation_study", name=STUDY)
    look("solved")
    s.query("ribs", "bodies", volumes=True)
    ribs = [rib(name) for name in RIBS if name != "root"]
    for uid in ribs:
        s.cmd("set_body_material", uid=uid, material="plywood_birch")
    look("material")
    s.undo(len(ribs))
    look("undone")
    set_value(s, "HingePlace", "0.70")
    look("hinge")
    s.undo()
    set_value(s, "RootChord", "330 mm")
    look("chord")
    s.cmd("solve_simulation_study", name=STUDY)
    look("again")
    a = s.run(cli, work, "changes")

    def current(key):
        return a[f"{key} results"]["current"]
    check([current(key) for key in ("solved", "material", "undone", "hinge", "chord", "again")]
          == [True, False, True, False, False, True], "which results are current")

    before, after = a["solved"], a["material"]
    check_same(before["surfaces"], after["surfaces"], 1e-9, "the surfaces under another material")
    check_same(before["controls"], after["controls"], 1e-9, "the control surfaces under another material")
    volume = volumes(a["ribs"])
    # The half counts twice.
    added = 2 * sum(volume[uid] for uid in ribs) * (PLYWOOD - BALSA) * 1e-6
    check_near(after["balance"]["mass"] - before["balance"]["mass"], added, 1e-3 * added, "the mass plywood adds")
    was, now = (one["balance"]["center_of_gravity"] for one in (before, after))
    check(math.dist(was, now) > 0.1, f"the center of gravity stays: {was}, {now}")

    def trim(key):
        return a[f"{key} flight"]["trim"]
    # Without a solve the flight has the aircraft as it is.
    check(trim("material")["angle_of_attack"] > trim("solved")["angle_of_attack"] + 0.05,
          f"heavier at the same speed: {trim('solved')}, {trim('material')}")
    check_same(trim("undone"), trim("solved"), 1e-9, "the flight after undo")
    check_near(named(a["hinge"]["controls"], "Aileron")["hinge"], 0.70, 1e-6, "the hinge moved")

    root = next(st for st in wing_of(a["chord"])["stations"] if st["at"] == 0)
    check_near(root["chord"], 330, 0.05, "the root's chord changed")
    # A longer root moves the quarter chord's lift against the weight; the
    # angle may stay, for the larger wing is heavier too.
    check(abs(trim("chord")["neutral_point_behind"] - trim("solved")["neutral_point_behind"]) > 1.0,
          f"the flight with another wing: {trim('solved')}, {trim('chord')}")
    check_near(a["again results"]["mass"], a["chord"]["balance"]["mass"], 1e-9, "the mass solved with")


MEASURED = ("wingspan", "planform_area", "aspect_ratio", "mean_aerodynamic_chord", "rib_count", "spar_length",
            "structure_volume", "structure_mass", "center_of_gravity_x", "center_of_gravity_y",
            "center_of_gravity_z")


def formulas(cli, work):
    shape = wing()
    s = Steps()
    s.add(wing_definition(symmetry="both"))
    s.add(structure_definition())
    s.query("weighed", "properties")
    for value in MEASURED:
        source = "F1" if value in ("wingspan", "planform_area") else "F2"
        s.add({"type": "measured_parameter", "parameter": f"{value}1 = 0", "value": value, "wing": source})
        s.good(f"F{3 + MEASURED.index(value)}")
    box = f"F{3 + len(MEASURED)}"
    s.add({"type": "box", "plane": "xy", "corner": [2000, 0], "length": "wingspan1 / 10",
           "width": "mean_aerodynamic_chord1", "height": "structure_mass1 * 1000 mm", "operation": "new_body"})
    s.good(box)
    s.query("parameters", "parameters")
    s.query("box", "properties", bodies=[f"{box}.b0"])

    # What comes before the parameter, and the parameter itself.
    measures = "wingspan1 is what MeasuredParameter1 measures: Wing1, before MeasuredParameter1 in the timeline"
    s.expect(command={"cmd": "set_parameter", "name": "RootChord", "expression": "wingspan1 / 5"},
             error_contains=measures)
    s.cmd("add_parameter", name="Share", expression="structure_mass1 * 1000 mm")
    s.expect(command={"cmd": "set_parameter", "name": "RibThickness", "expression": "Share / 50"},
             error_contains="structure_mass1 is what MeasuredParameter8 measures")
    s.undo()
    s.expect(command={"cmd": "set_parameter", "name": "wingspan1", "expression": "2 m"},
             error_contains="cannot be set")
    s.expect(command={"cmd": "add_feature", "def": {"type": "measured_parameter", "parameter": "ribs = 0",
                                                    "value": "rib_count", "wing": "F1"}},
             error_contains="choose a Wing Structure")

    # A material and a chord, and what uses them.
    s.cmd("set_body_material", uid=rib("p1"), material="plywood_birch")
    s.query("material", "parameters")
    s.query("heavier box", "properties", bodies=[f"{box}.b0"])
    s.undo()
    set_value(s, "RootChord", "330 mm")
    s.query("chord", "parameters")
    s.query("other box", "properties", bodies=[f"{box}.b0"])
    s.undo()

    # A second structure in the same wing, with thicker ribs.
    second = f"F{4 + len(MEASURED)}"
    thicker = again(structure_definition())
    thicker["ribs"][0]["thickness"] = 3
    s.add(thicker)
    s.good(second)
    s.query("compared", "wing_structure_comparison", structures=["F2", second])
    a = s.run(cli, work, "formulas")

    def values(key):
        return {row["name"]: row["value"] for row in a[key]}
    found, total = values("parameters"), a["weighed"]["total"]
    area = 2 * shape.planform()
    squares = 2 * sum(simpson(lambda z, i=i: shape.chord(z, i) ** 2, shape.z[i], shape.z[i + 1], 200)
                      for i in range(len(SPANS)))
    span = 2 * shape.half_span
    center = total["center_of_mass"]
    wanted = {"wingspan": (span, 1e-6), "planform_area": (area, 1e-3), "aspect_ratio": (span ** 2 / area, 1e-6),
              "mean_aerodynamic_chord": (squares / area, 1e-4), "rib_count": (2 * len(RIBS) - 1, 0),
              "structure_volume": (total["volume"], 1e-6 * total["volume"]),
              "structure_mass": (total["mass"], 1e-6 * total["mass"]),
              **{f"center_of_gravity_{axis}": (center[k], 1e-4) for k, axis in enumerate("xyz")}}
    for name, (value, within) in wanted.items():
        check_near(found[f"{name}1"], value, within, name)
    # Two spars on two halves, straight in every panel.
    straight = 0.0
    for ratio in (0.30, 0.65):
        ends = [(*shape.on_chord(z, ratio), z) for z in shape.z]
        straight += 2 * sum(math.dist(p, q) for p, q in zip(ends, ends[1:]))
    check_near(found["spar_length1"], straight, 0.005 * straight, "the length of the spars")

    def boxed(key, box_key):
        at = values(key)
        check_near(a[box_key]["total"]["volume"],
                   at["wingspan1"] / 10 * at["mean_aerodynamic_chord1"] * at["structure_mass1"] * 1000,
                   0.01, f"the box of the values ({key})")
        return at
    boxed("parameters", "box")
    heavier = boxed("material", "heavier box")
    check(heavier["structure_mass1"] > found["structure_mass1"] + 1e-4, "a rib of plywood is no heavier")
    check(heavier["structure_volume1"] == found["structure_volume1"], "a material changes the volume")
    wider = boxed("chord", "other box")
    check(wider["planform_area1"] > found["planform_area1"] and wider["wingspan1"] == found["wingspan1"],
          "another chord changes the area and not the span")

    compared = a["compared"]
    first, other = compared["structures"]
    check(compared["same_shape"], f"two structures in one wing: {compared['notes']}")
    check_near(first["mass"], total["mass"], 1e-6 * total["mass"], "the first structure's mass")
    change = compared["change"]
    check((change["rib_count"], round(change["spar_length"], 6)) == (0, 0), f"what is the same: {change}")
    check(change["mass"] > 0.0 and change["volume"] > 0.0, f"thicker ribs: {change}")
    check_near(other["mass"] - first["mass"], change["mass"], 1e-9, "the change of the mass")


CASES = (halves, changes, formulas)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", help="only this one (more than once: these)")
    run_cases(CASES, parser.parse_args())


if __name__ == "__main__":
    main()
