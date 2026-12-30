#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""What a Wing and a Wing Structure refuse and what they warn of, with the
real kernel through `mitcad-cli mcp` (mitcad#7196).

    python3 wing-validation-test.py --cli <mitcad-cli> --work <folder>

- Values that make no wing or no structure are refused in words, and leave the
  design as it was: its timeline, parameters, bodies and undo steps. The
  queries the panels ask while a value is typed say the same words.
- What only does not fit (docs/wings.md, "Checks") is made and warned of, with
  the rib and the spars it is about; one undo step takes it away.

The sizes come from the four-digit formula: a 0012 of 100 mm of chord is
6.002 mm thick on either side of its chord at 30 % of it.
"""

import argparse
import json
import re

from wing_mcp import Design, Findings, Session

# A topological name, a rib's key or the tail of a failure's places: nothing
# of these is for a person.
FOR_AGENTS = re.compile(r"\[placed|\b[Frsx]\d+[:.]|\bE\{")


def naca(thickness=0.12, camber=0, position=0):
    return {"type": "naca_four_digit", "camber_ratio": camber,
            "camber_position_ratio": position, "thickness_ratio": thickness}


def wing(**fields):
    """One panel 200 mm long of a 100 mm chord."""
    made = {"type": "wing", "plane": "xy", "center": [0, 300], "span": 200, "root_chord": 100,
            "root_profile": naca(), "operation": "new_body", **fields}
    return {key: value for key, value in made.items() if value is not None}


def panels(first=None, second=None, **fields):
    """Two panels of 200 and 100 mm."""
    return wing(span=None, sections=[{"id": "p1", "span": 200, "chord": 100, **(first or {})},
                                     {"id": "p2", "span": 100, "chord": 80, **(second or {})}],
                **fields)


def tip(kind, **fields):
    return wing(wingtip={"type": kind, **fields})


# (what, definition, words of the refusal, whether wing_info is asked too)
WINGS = [
    ("an airfoil without thickness", wing(root_profile=naca(0)),
     "the thickness of an airfoil must be from 0.1 %", True),
    ("a camber of 60 %", wing(root_profile=naca(0.12, 0.6, 0.4)),
     "the camber of an airfoil must be from 0 % to 50 %", True),
    ("a camber at the leading edge", wing(tip_profile=naca(0.12, 0.02, 0)),
     "tip profile: the camber position of a cambered airfoil", True),
    ("a file that is no airfoil", wing(root_profile={"type": "file", "text": "0 0\n10 0\n10 5\n"}),
     "the file is not an airfoil", False),
    ("an outer section's bad airfoil", panels(second={"profile": naca(1.5)}),
     "profile of the section “Station 2”: the thickness of an airfoil", True),
    ("no span", wing(span=0), "the wing's span is zero or too short to model", True),
    ("a panel without span", panels(second={"span": 0}),
     "the span of the panel “Panel 2” is zero or too short to model", True),
    ("panels to different sides", panels(second={"span": -100}),
     "all panels of a wing run to the same side", True),
    ("no chord", wing(root_chord=0), "root chord must be greater than zero", True),
    ("a section's negative chord", panels(second={"chord": -80}), "must be greater than zero", True),
    ("a sweep of 90 degrees", wing(sweep_angle="90 deg"), "sweep must be less than 90 degrees",
     True),
    ("a panel twisted too far",
     wing(span=1, root_chord=400, tip_chord=20, twist_angle="80 deg", twist_axis_ratio=1),
     "twisted too far", True),
    ("an incidence beside a twist",
     panels(second={"incidence_angle": "1 deg", "twist_angle": "1 deg"}),
     "either an incidence or a twist, not both", True),
    ("one sharp section", panels(second={"trailing_edge": {"type": "sharp"}}),
     "some sections of the wing have a sharp trailing edge and others do not", True),
    ("a bevel of 95 degrees", tip("beveled", rotation_angle="95 deg"),
     "beveled end must be turned less than 90 degrees", True),
    # 1 mm at the upper edge, where the plane leans 6 tan 30 = 3.5 mm.
    ("a bevel into the panel", tip("beveled", extension=1, rotation_angle="30 deg"),
     "beveled end would cut into the last panel", True),
    ("a tip without length", tip("rounded", extension=0),
     "the wingtip's extension is zero or too short to model", True),
    ("an end point behind the chord", tip("elliptical", termination_ratio="150 %"),
     "end point must lie on the chord", True),
    ("a pointed tip inwards", tip("pointed", extension=-20),
     "the wingtip's extension is zero or too short to model", True),
    ("a raked tip without an end", tip("raked", chord_ratio=0),
     "the chord at the wingtip's end must be greater than zero", True),
    ("a raked tip along the root", tip("raked", sweep_angle="90 deg"),
     "the wingtip's sweep must be less than 90 degrees", True),
    ("a corner larger than the tip", tip("raked", extension=20, leading_edge_radius=500),
     "a corner radius of the wingtip is too large", True),
    ("a parameter that is not there", wing(span="Missing * 2"), "Missing", True),
    ("a formula cut short", wing(span="200 mm +"), "end of the expression", True),
    ("a length and an angle", wing(span="200 mm + 5 deg"), "cannot apply “+” to length and angle",
     True),
    ("a division by zero", wing(root_chord="100 mm / 0"), "division by zero", True),
    # The name must not stay without its wing.
    ("a new name with a bad value", wing(span="LostSpan = 0 mm"),
     "the wing's span is zero or too short to model", True),
]


def end(panel, at, chord="30 %", **fields):
    return {key: value for key, value in {"panel": panel, "at_ratio": at, "chord_ratio": chord,
                                          **fields}.items() if value is not None}


def rod(diameter, chord="30 %", number=1, **fields):
    """A straight rod through both panels at one share of the chord."""
    return {"id": f"s{number}", "section": {"type": "rod", "diameter": diameter},
            "start": end("p1", 0, chord), "end": end("p2", 1, chord), **fields}


def ribs(**fields):
    return {"id": "r1", "distribution": {"type": "count", "count": 3}, "thickness": 2, **fields}


def structure(source="F1", **fields):
    made = {"type": "wing_structure", "source": source, "ribs": [ribs()], "spars": [rod(4)],
            **fields}
    return {key: value for key, value in made.items() if value is not None}


# (what, definition, words of the refusal)
STRUCTURES = [
    ("a negative skin allowance", structure(skin={"upper_allowance": -1}),
     "the room kept for the skin must not be negative"),
    ("a wall thicker than its tube",
     structure(spars=[{**rod(4), "section": {"type": "tube", "diameter": 4, "wall": 2.5}}]),
     "does not fit its tube"),
    ("a spar without size", structure(spars=[rod(0)]),
     "the sizes of the section of Spar must be greater than zero"),
    ("a spar's end past its panel by a share", structure(spars=[{**rod(4), "end": end("p2", 1.5)}]),
     "an end of Spar lies outside its panel"),
    ("a spar's end behind the wing", structure(spars=[{**rod(4), "end": end("p2", 1, 1.2)}]),
     "an end of Spar lies outside the chord"),
    ("a spar in a panel that is not there", structure(spars=[{**rod(4), "end": end("p7", 1)}]),
     "a panel that the structure names is not among its panels"),
    ("two spars with one id", structure(spars=[rod(4), rod(4, "60 %")]),
     "two spars have the same id"),
    ("one rib", structure(ribs=[ribs(distribution={"type": "count", "count": 1})]),
     "must be a whole number from 2 to"),
    ("no spacing", structure(ribs=[ribs(distribution={"type": "max_spacing", "spacing": 0})]),
     "the spacing of Rib must be greater than zero"),
    ("ribs without thickness", structure(ribs=[ribs(thickness=0)]),
     "the thickness of Rib must be greater than zero"),
    ("two overrides of one rib",
     structure(overrides=[{"rib": "r1:root", "thickness": 3}, {"rib": "r1:root", "thickness": 4}]),
     "two overrides are for the same rib"),
    ("a material that is not there", structure(ribs=[ribs(material="no_such_wood")]),
     "a material that the design does not know"),
    ("neither ribs nor spars", structure(ribs=[], spars=[]), "needs a rib group, a spar or another part"),
    ("ribs in a box", structure(source="F2"), "choose a Wing feature"),
    ("a parameter that is not there", structure(ribs=[ribs(thickness="Missing * 2")]), "Missing"),
    ("a division by zero", structure(ribs=[ribs(thickness="2 mm / 0")]), "division by zero"),
    ("a new name with a bad value", structure(ribs=[ribs(thickness="LostThickness = 0 mm")]),
     "the thickness of Rib must be greater than zero"),
    # Values that are only wrong on this wing.
    ("a skin thicker than the wing",
     structure(skin={"upper_allowance": 7, "lower_allowance": 7}), "leave nothing of a rib"),
    ("a spar's end past its panel by a distance",
     structure(spars=[{**rod(4), "end": end("p2", None, at_distance=150)}]),
     "a spar ends outside its wing panel"),
    ("a spar's end behind the wing by a distance",
     structure(spars=[{**rod(4), "end": end("p2", 1, None, chord_distance=150)}]),
     "a spar's place on the chord lies outside the wing"),
    ("a spar that ends before it starts",
     structure(spars=[{**rod(4), "start": end("p2", 0.5), "end": end("p1", 0.5)}]),
     "a spar must end farther from the wing's root than it starts"),
    ("ribs without end", structure(ribs=[ribs(distribution={"type": "spacing", "spacing": 0.1})]),
     "there are more than 399 ribs between two ends"),
    ("offsets longer than the panel", structure(ribs=[ribs(start_offset=250)]),
     "leave no room for the ribs"),
    ("a rib thicker than the wing is long", structure(ribs=[ribs(thickness=400)]),
     "a rib is thicker than the wing panel it lies in"),
    ("a half that is not there", structure(sides="mirrored"), "the wing has no mirrored half"),
]
# The query of a definition does not know the materials.
NOT_ASKED = {"a material that is not there"}


def rectangle(width, height, **fields):
    return {**rod(1, **fields), "section": {"type": "rectangle", "width": width, "height": height}}


OUT = "A spar stands out of the room the skin leaves inside the wing."
EXIT = "The opening for a spar breaks through the rib's outline, although it is a hole."
THIN = "Less than the least material wanted is left between the opening for a spar and the rib's"
OVER = "The openings for two spars run into each other in a rib."
THROUGH = "Two spars run through each other."
PARTS = "The openings for the spars part a rib into pieces."
PAST = "A rib that leans goes past the end of the wing's panels."
GONE = "A rib that has values of its own is not there any more"
NO_SPAR = "A rib has an opening of its own for a spar that the structure does not have any more"

# The wing of these has one panel of a constant 0012, chord 100 and span 200.
# (what, definition's parts, {kind: message}, spars of the findings, the
# finding whose amount is known and that amount with its tolerance)
ONE = {"end": end("p1", 1)}
WARNINGS = [
    # Rods 4 mm apart with openings of 5 mm.
    ("overlapping openings",
     {"spars": [rod(3, clearance=1, **ONE),
                {**rod(3, number=2, clearance=1), "start": end("p1", 0, "34 %"),
                 "end": end("p1", 1, "34 %")}]},
     {"overlapping_openings": OVER}, ["s1", "s2"], None),
    # 11.9 mm high between surfaces that are 12.0 mm apart; its opening 12.9.
    ("a rib in two parts", {"spars": [rectangle(4, 11.9, clearance=0.5, **ONE)]},
     {"surface_exit": EXIT, "disconnected": PARTS}, ["s1"], None),
    # 5 mm up with a radius of 2: 7 mm, the surface at 6.
    ("a spar out of the wing",
     {"ribs": None, "spars": [rod(4, vertical={"offset": 5}, **ONE)]},
     {"envelope": OUT}, ["s1"], ("envelope", 1.0, 0.03)),
    # Its top at 5 mm, its opening's at 6.5.
    ("an opening through the surface",
     {"spars": [rod(4, vertical={"offset": 3}, clearance=1.5, **ONE)]},
     {"surface_exit": EXIT}, ["s1"], None),
    # Rods of 6 mm, 3 mm apart.
    ("spars through each other",
     {"ribs": None, "spars": [rod(6, **ONE), {**rod(6, number=2), "start": end("p1", 0, "33 %"),
                                              "end": end("p1", 1, "33 %")}]},
     {"spar_interference": THROUGH}, ["s1", "s2"], ("spar_interference", 3.0, 0.02)),
    # A radius of 4.5 under a surface at 6.002.
    ("little material", {"spars": [rod(9, **ONE)]}, {"little_material": THIN}, ["s1"],
     ("little_material", 1.5, 0.02)),
    ("leaning ribs", {"ribs": [ribs(orientation={"type": "angle", "angle": "30 deg"})],
                      "spars": None}, {"past_end": PAST}, [], None),
    # The third of five intervals is no rib among two.
    ("an override without its rib",
     {"overrides": [{"rib": "r1:p1.3", "of": 5, "thickness": 4}], "spars": None},
     {"unresolved_override": GONE}, [], None),
    ("an opening without its spar",
     {"overrides": [{"rib": "r1:root", "cutouts": [{"spar": "s9", "type": "none"}]}],
      "spars": None}, {"unresolved_override": NO_SPAR}, ["s9"], None),
]


def words_of(content):
    """All a refusal says, and what a person reads of it."""
    said = str(content.get("error"))
    return f"{said}\n{content.get('error_detail', '')}", said


def refused(design, found, what, command, words, before):
    """The command changes nothing and says why."""
    error, content = design.attempt(command)
    everything, said = words_of(content)
    after = design.state()
    found.expect(error and words in everything,
                 f"{what}: not refused with “{words}”: {json.dumps(content)[:400]}")
    found.expect(len(said) > 20 and not FOR_AGENTS.search(said), f"{what}: a person reads “{said}”")
    changed = [key for key in before if before[key] != after[key]]
    if not found.expect(not changed, f"{what}: refused, yet it changed the design's "
                        f"{', '.join(changed)}"):
        # The next cases start from the design as it was.
        while design.query({"query": "document"})["undo_depth"] > before["undo"][0]:
            design.undo()


def told(design, found, what, query, words):
    """The query answers a definition without a result with a sentence."""
    said = design.query(query).get("error")
    found.expect(isinstance(said, str) and words in said and "[placed" not in said,
                 f"{what}: {query['query']} says {said!r}, not “{words}”")


def check_warning(design, found, what, parts, kinds, spars, amount):
    """Made with its warnings, which one undo takes away."""
    definition = structure(source="F3", **parts)
    before = design.state()
    info = design.query({"query": "wing_structure_info", "def": definition})
    findings = info.get("findings", [])
    seen = {f["kind"] for f in findings}
    if not found.expect(seen == set(kinds), f"{what}: finds {sorted(seen)}, not {sorted(kinds)}: "
                        f"{info.get('error')}"):
        return
    for finding in findings:
        found.expect(kinds[finding["kind"]] in finding["message"]
                     and not FOR_AGENTS.search(finding["message"]),
                     f"{what}: says “{finding['message']}”")
        found.expect(finding["spars"] == spars, f"{what}: about {finding['spars']}, not {spars}")
    found.expect("strong enough" in info["note"], f"{what}: the note is “{info['note']}”")
    if amount:
        kind, size, near = amount
        measured = [f.get("amount") for f in findings if f["kind"] == kind]
        found.expect(all(m is not None and abs(m - size) <= near for m in measured),
                     f"{what}: measures {measured}, not {size}")
    if what == "an override without its rib":
        found.expect(info["unresolved"] == [{"rib": "r1:p1.3", "of": 5, "choices": ["r1:p1.1"]}],
                     f"{what}: {info['unresolved']}")
    error, content = design.attempt({"cmd": "add_feature", "def": definition})
    if not found.expect(not error, f"{what}: refused: {json.dumps(content)[:400]}"):
        return
    warned = " ".join(content["result"].get("warnings", []))
    for message in kinds.values():
        found.expect(message in warned, f"{what}: made without the warning “{message}”: {warned}")
    after = design.state()
    found.expect(len(after["timeline"]["features"]) == len(before["timeline"]["features"]) + 1,
                 f"{what}: not one feature more")
    count = len(info["ribs"]) + sum(len(spar["members"]) for spar in info["spars"])
    bodies = design.listed({"query": "bodies"}, "bodies")
    made = [b for b in bodies if b["uid"].startswith(f"{content['result']['uid']}.")]
    found.expect(len(made) == count, f"{what}: {len(made)} bodies, not {count}")
    design.undo()
    left = design.state()
    found.expect(all(left[key] == before[key] for key in ("timeline", "parameters", "bodies")),
                 f"{what}: undone, the design is another")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    session = Session(args.cli, args.work, "mitcad-wing-validation-test")
    design, found = Design(session), Findings()

    names = {"span": "FirstSpan = 200 mm"}
    design.command({"cmd": "add_feature", "def": panels(first=names, center=[0, 0])})
    design.command({"cmd": "add_feature", "def": {
        "type": "box", "plane": "xy", "corner": [300, 0], "length": 10, "width": 10,
        "height": 10, "operation": "new_body"}})
    design.command({"cmd": "add_feature", "def": wing()})
    design.command({"cmd": "add_feature", "def": structure(
        ribs=[ribs(thickness="RibThickness = 2 mm")])})

    before = design.state()
    features = before["timeline"]["features"]
    found.expect([f["status"] for f in features] == ["ok"] * 4,
                 f"the design to begin with: {features}")
    for what, definition, words, asked in WINGS:
        refused(design, found, what, {"cmd": "add_feature", "def": definition}, words, before)
        if asked:
            told(design, found, what, {"query": "wing_info", "def": definition}, words)
    for what, definition, words in STRUCTURES:
        refused(design, found, what, {"cmd": "add_feature", "def": definition}, words, before)
        if what not in NOT_ASKED:
            told(design, found, what, {"query": "wing_structure_info", "def": definition}, words)

    # The same of features that are there: they stay what they were.
    for what in ("no span", "a bevel into the panel", "a new name with a bad value"):
        _, definition, words, _ = next(row for row in WINGS if row[0] == what)
        refused(design, found, f"edited to {what}",
                {"cmd": "edit_feature", "uid": "F3", "def": definition}, words, before)
    for what in ("a wall thicker than its tube", "a new name with a bad value",
                 "a skin thicker than the wing"):
        _, definition, words = next(row for row in STRUCTURES if row[0] == what)
        refused(design, found, f"edited to {what}",
                {"cmd": "edit_feature", "uid": "F4", "def": definition}, words, before)
    for what, edit, words in (
            ("the only panel removed", {"uid": "F3", "op": "remove", "section": "p1"},
             "its last one stays"),
            ("a panel split at its end", {"uid": "F1", "op": "split", "section": "p2",
                                          "at_ratio": "100 %"},
             "a panel is split"),
            ("a section that is not there", {"uid": "F1", "op": "insert", "section": "p9"},
             "the wing has no section")):
        refused(design, found, what, {"cmd": "edit_wing_sections", **edit}, words, before)

    for row in WARNINGS:
        check_warning(design, found, *row)
    session.close()
    found.close(f"{len(WINGS)} wings and {len(STRUCTURES)} structures refused, "
                f"{len(WARNINGS)} warned of")


if __name__ == "__main__":
    main()
