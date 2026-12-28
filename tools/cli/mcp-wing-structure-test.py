#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""An agent makes a wing with its ribs and spars through MCP, looks at them
and edits them, with the real kernel (mitcad#7196).

    python3 mcp-wing-structure-test.py --cli <mitcad-cli> --work <folder>

The half wing of docs/wings.md's example: panels of 600 and 400 mm, chords of
300, 240 and 150 mm, NACA 2412, 2412 and 0012, eleven ribs no farther apart
than 100 mm, a 12 mm tube at 30 % and a 3 by 6 mm bar at 65 % of the chord.

- The reference names every command, query and feature an agent needs.
- Sections are inserted, split and removed, a wingtip is chosen.
- The ribs, the spars, their bodies, materials, names and openings are the
  definition's; single ribs and a spar are edited; an override follows its
  rib, and one without a rib is told with the ribs to choose from.
- What does not fit is told before anything is made; a wrong value is refused.
- The values are parameters: formulas change the whole wing.
- Each part becomes a component; saved and opened it is all the same.

Expected sizes are worked out here from the example's numbers and the area of
a NACA 2412 section, which a program without MitCad's code integrated.
"""

import argparse
import json
import math

from wing_mcp import Design, Findings, Session

# Of a chord of 1 (airfoil-families-test.py).
AREA_2412 = 0.08228209


def naca(camber, position):
    return {"type": "naca_four_digit", "camber_ratio": camber,
            "camber_position_ratio": position, "thickness_ratio": "12 %"}


WING = {"type": "wing", "plane": "xy", "root_chord": "300 mm", "root_profile": naca("2 %", "40 %"),
        "sections": [
            {"id": "p1", "name": "Inner", "span": "HalfSpan * 0.6", "chord": "240 mm"},
            {"id": "p2", "name": "Outer", "span": "HalfSpan * 0.4", "chord": "150 mm",
             "profile": naca(0, 0)}],
        "symmetry": "both", "operation": "new_body"}


def spar(number, name, section, chord, clearance, material):
    return {"id": f"s{number}", "name": name, "section": section,
            "start": {"panel": "p1", "at_ratio": "0 %", "chord_ratio": chord},
            "end": {"panel": "p2", "at_ratio": "100 %", "chord_ratio": chord},
            "path": {"type": "per_panel"}, "clearance": clearance, "material": material}


STRUCTURE = {
    "type": "wing_structure", "source": "F1", "sides": "first",
    "ribs": [{"id": "r1", "distribution": {"type": "max_spacing", "spacing": "RibSpacing = 100 mm"},
              "thickness": "RibThickness = 2 mm", "material": "wood_balsa"}],
    "overrides": [{"rib": "r1:root", "thickness": "3 mm", "material": "plywood_birch"}],
    "spars": [spar(1, "Main Spar", {"type": "tube", "diameter": "SparDiameter = 12 mm",
                                    "wall": "1 mm"}, "30 %", "0.15 mm", "carbon_fiber"),
              spar(2, "Rear Spar", {"type": "rectangle", "width": "3 mm", "height": "6 mm"},
                   "65 %", "0.1 mm", "wood_spruce")]}


def near(value, wanted, by=1e-6):
    return isinstance(value, (int, float)) and abs(value - wanted) <= by


def keys(first, second):
    """The ribs' keys from the root, with so many inside each panel."""
    return ["r1:root", *(f"r1:p1.{n}" for n in range(1, first + 1)), "r1:p1",
            *(f"r1:p2.{n}" for n in range(1, second + 1)), "r1:tip"]


class Agent(Design):
    def __init__(self, session, found, document=None):
        super().__init__(session, document)
        self.found = found

    def info(self, **fields):
        return self.query({"query": "wing_structure_info", **(fields or {"uid": "F2"})})

    def wing(self):
        return self.query({"query": "wing_info", "uid": "F1"})

    def edit(self, uid, change):
        """As an agent edits: the definition read, changed and sent back."""
        definition = self.query({"query": "feature", "uid": uid})["def"]
        change(definition)
        return self.command({"cmd": "edit_feature", "uid": uid, "def": definition})

    def expect(self, condition, message):
        return self.found.expect(condition, message)

    def layout(self, what, wanted):
        """The ribs' keys; the answer's ribs by them."""
        info = self.info()
        ribs = {rib["key"]: rib for rib in info.get("ribs", [])}
        self.expect(list(ribs) == wanted, f"{what}: the ribs {list(ribs)}, not {wanted}: "
                    f"{info.get('error')}")
        return info, ribs


def check_reference(agent):
    """What an agent finds before it starts."""
    session = agent.session
    contents = json.dumps(session.tool("model_reference", {}))
    names = {"command": ["edit_wing_sections"],
             "query": ["wing_sections", "wing_info", "wing_structure_info"],
             "feature": ["wing", "wing_structure"]}
    for kind, listed in names.items():
        for name in listed:
            agent.expect(f'"{name}"' in contents, f"the reference's contents do not list {name}")
            error, answer = session.call("model_reference", {kind: name})
            agent.expect(not error and answer, f"no {kind} {name} in the reference: {answer}")
            if kind != "query":
                key = "schema" if kind == "command" else "example"
                agent.expect(answer.get(key), f"the {kind} {name} comes without its {key}")
    guide = json.dumps(session.tool("model_reference", {"guide": "choosing-features"}))
    agent.expect("wing_structure" in guide, "the guide does not tell of the wing structure")


def check_sections(agent):
    """Sections inserted, split and removed, and the wingtip."""
    def stations(what, wanted):
        found = [(s["id"], s["at"], s["chord"]) for s in agent.wing()["stations"]]
        agent.expect(len(found) == len(wanted) and all(
            a[0] == b[0] and near(a[1], b[1]) and near(a[2], b[2])
            for a, b in zip(found, wanted)), f"{what}: the stations {found}, not {wanted}")

    whole = [("root", 0, 300), ("p1", 600, 240), ("p2", 1000, 150)]
    stations("made", whole)
    info = agent.wing()
    for key, wanted in (("half_span", 1000), ("wingspan", 2000),
                        ("planform_area", 2 * (270 * 600 + 195 * 400))):
        agent.expect(near(info[key], wanted, 1e-3), f"{key} is {info[key]}, not {wanted}")

    def edit(op, **fields):
        return agent.command({"cmd": "edit_wing_sections", "uid": "F1", "op": op, **fields})

    made = edit("split", section="p2", at_ratio="50 %")
    agent.expect(made["section"] == "p3", f"the split section is {made['section']}")
    stations("split", [*whole[:2], ("p3", 800, 195), whole[2]])
    made = edit("insert", section="p1")
    agent.expect(made["section"] == "p4", f"the inserted section is {made['section']}")
    stations("inserted", [whole[0], ("p4", 300, 270), whole[1], ("p3", 800, 195), whole[2]])
    agent.expect(near(agent.wing()["planform_area"], info["planform_area"], 1e-3),
                 "a split and an insert keep the wing's area")
    edit("remove", section="p3")
    stations("removed", [whole[0], ("p4", 300, 270), whole[1], ("p2", 800, 150)])
    for _ in range(3):
        agent.undo()
    stations("undone", whole)
    # The query of the panel gives the same without a change.
    asked = agent.query({"query": "wing_sections", "uid": "F1", "op": "split", "section": "p2"})
    agent.expect([s["id"] for s in asked["def"]["sections"]] == ["p1", "p3", "p2"]
                 and asked["section"] == "p3", f"wing_sections gives {asked}")
    stations("asked", whole)

    agent.edit("F1", lambda d: d.update(wingtip={"type": "raked", "extension": "TipLength = 40 mm",
                                                 "chord_ratio": "50 %"}))
    info = agent.wing()
    agent.expect(near(info["half_span"], 1000) and near(info["half_span_with_tip"], 1040)
                 and near(info["wingspan"], 2080), f"with a tip of 40 mm: {info['wingspan']} mm")


def check_parts(agent):
    """The eleven ribs and four spar bodies are what was asked for."""
    info, ribs = agent.layout("made", keys(5, 3))
    agent.expect(info["counts"] == {"ribs": 11, "spars": 4, "openings": 22}
                 and info["findings"] == [] and info["unresolved"] == [],
                 f"made: {info['counts']}, {info['findings']}")
    agent.expect("strong enough" in info["note"], f"the note is “{info['note']}”")
    places = [rib["at"] for rib in info["ribs"]]
    agent.expect(all(near(a, 100 * i) for i, a in enumerate(places)), f"the ribs are at {places}")
    root, inside = ribs["r1:root"], ribs["r1:p1.3"]
    agent.expect(near(root["thickness"], 3) and root["material"] == "plywood_birch",
                 f"the root's rib is {root['thickness']} mm of {root['material']}")
    agent.expect(near(inside["thickness"], 2) and inside["material"] == "wood_balsa"
                 and inside["name"] == "Rib 4" and inside["uid"] == "F2.b1001003"
                 and inside["of"] == 6, f"the rib at 300 mm is {inside}")
    main, rear = info["spars"]
    agent.expect(near(main["opening"]["diameter"], 12.3) and near(rear["opening"]["width"], 3.2)
                 and near(rear["opening"]["height"], 6.2),
                 f"the openings are {main['opening']} and {rear['opening']}")
    names = [member["name"] for one in info["spars"] for member in one["members"]]
    agent.expect(names == ["Main Spar Inner", "Main Spar Outer", "Rear Spar Inner",
                           "Rear Spar Outer"], f"the spars are {names}")

    bodies = {b["uid"]: b for b in agent.listed({"query": "bodies", "volumes": True}, "bodies")}
    parts = [part for one in (info["ribs"], main["members"], rear["members"]) for part in one]
    agent.expect(len(bodies) == 16 and all(
        bodies.get(part["uid"], {}).get("name") == part["name"]
        and bodies[part["uid"]]["kind"] == "solid" for part in parts),
        f"the bodies are {[(b['uid'], b['name'], b.get('kind')) for b in bodies.values()]}")
    agent.expect(bodies["F1.b0"].get("reference") is True, "the wing is told to be a reference")
    left = agent.query({"query": "properties"}).get("left_out", [])
    agent.expect([one["body"] for one in left] == ["F1.b0"], f"left out of the mass: {left}")
    check_volume(agent, "F2.b1001003", 2)


def check_volume(agent, body, thickness):
    """The rib 300 mm out: its chord is 270 mm, less the two openings."""
    area = AREA_2412 * 270 ** 2 - math.pi / 4 * 12.3 ** 2 - 3.2 * 6.2
    volumes = {b["uid"]: b["volume"]
               for b in agent.listed({"query": "bodies", "volumes": True}, "bodies")}
    agent.expect(near(volumes.get(body), thickness * area, 1e-3 * thickness * area),
                 f"{body} has {volumes.get(body)} mm³, not {thickness * area:.1f}")


def check_edits(agent):
    """An override, another number of ribs and a spar's sizes."""
    def thicker(definition):
        definition["overrides"].append({
            "rib": "r1:p1.3", "of": 6, "thickness": "4 mm",
            "cutouts": [{"spar": "s2", "type": "slot_above"}]})
    agent.edit("F2", thicker)
    _, ribs = agent.layout("overridden", keys(5, 3))
    kinds = {o["spar"]: o["type"] for o in ribs["r1:p1.3"]["openings"]}
    agent.expect(near(ribs["r1:p1.3"]["thickness"], 4) and near(ribs["r1:p1.2"]["thickness"], 2)
                 and kinds == {"s1": "hole", "s2": "slot_above"},
                 f"the rib with values of its own: {ribs['r1:p1.3']['thickness']} mm, {kinds}")

    # 600 / 75 = 8 intervals: 3 of 6 is 4 of 8.
    spacing = {"cmd": "set_parameter", "name": "RibSpacing"}
    agent.command({**spacing, "expression": "75 mm"})
    info, ribs = agent.layout("75 mm apart", keys(7, 5))
    thick = [key for key, rib in ribs.items() if near(rib["thickness"], 4)]
    agent.expect(thick == ["r1:p1.4"] and info["unresolved"] == [],
                 f"75 mm apart the override is on {thick}")
    # 7 intervals have no rib in the middle.
    agent.command({**spacing, "expression": "90 mm"})
    info, ribs = agent.layout("90 mm apart", keys(6, 4))
    agent.expect(info["unresolved"] == [{"rib": "r1:p1.3", "of": 6,
                                         "choices": [f"r1:p1.{n}" for n in range(1, 7)]}]
                 and not any(near(rib["thickness"], 4) for rib in ribs.values()),
                 f"90 mm apart: {info['unresolved']}")
    timeline = agent.query({"query": "timeline"})["features"]
    status = next(f["status"] for f in timeline if f["uid"] == "F2")
    agent.expect(status == "warning", f"an override without its rib leaves the feature {status}")
    # Given to another rib, as the answer offers.
    def given(definition):
        lost = definition["overrides"][-1]
        lost.update(rib="r1:p1.4", of=7)
    agent.edit("F2", given)
    info, ribs = agent.layout("given to another rib", keys(6, 4))
    agent.expect(info["unresolved"] == [] and near(ribs["r1:p1.4"]["thickness"], 4),
                 f"given to another rib: {info['unresolved']}")
    for _ in range(3):
        agent.undo()
    agent.layout("undone", keys(5, 3))

    agent.command({"cmd": "set_parameter", "name": "SparDiameter", "expression": "10 mm"})
    agent.edit("F2", lambda d: d["spars"][0].update(clearance="0.25 mm"))
    main = agent.info()["spars"][0]
    agent.expect(near(main["section"]["diameter"], 10) and near(main["opening"]["diameter"], 10.5),
                 f"the thinner spar: {main['section']}, {main['opening']}")
    for _ in range(2):
        agent.undo()


def check_fit(agent):
    """What does not fit is told of a definition; a wrong one is refused."""
    before = agent.state()
    definition = agent.query({"query": "feature", "uid": "F2"})["def"]
    for end in ("start", "end"):
        definition["spars"][1][end]["chord_ratio"] = "33 %"
    info = agent.info(uid="F2", **{"def": definition})
    overlaps = [f for f in info["findings"] if f["kind"] == "overlapping_openings"]
    agent.expect(overlaps and all(f["spars"] == ["s1", "s2"] and f["places"] and f["message"]
                                  for f in overlaps),
                 f"spars beside each other: {[f['kind'] for f in info['findings']]}")
    definition = agent.query({"query": "feature", "uid": "F2"})["def"]
    definition["spars"][0]["section"]["wall"] = "7 mm"
    said = agent.info(uid="F2", **{"def": definition}).get("error", "")
    error, content = agent.attempt({"cmd": "edit_feature", "uid": "F2", "def": definition})
    for text in (said, str(content.get("error"))):
        agent.expect("wall of Main Spar does not fit its tube" in text,
                     f"a wall of 7 mm: “{text}”")
    agent.expect(error and agent.state() == before, "a refused edit changes nothing")


def check_wing_edits(agent):
    """The structure follows its wing."""
    agent.command({"cmd": "edit_wing_sections", "uid": "F1", "op": "split", "section": "p2"})
    info, ribs = agent.layout("a panel split", [*keys(5, 0)[:-1], "r1:p3.1", "r1:p3", "r1:p2.1",
                                                "r1:tip"])
    agent.expect(all(near(rib["at"], 100 * i) for i, rib in enumerate(info["ribs"]))
                 and [len(one["members"]) for one in info["spars"]] == [3, 3],
                 "a panel split keeps the ribs' places and gives each spar one body more")
    agent.undo()
    # Panels of 540 and 360 mm: 6 and 4 intervals of 90 mm.
    agent.command({"cmd": "set_parameter", "name": "HalfSpan", "expression": "900 mm"})
    info, ribs = agent.layout("a shorter wing", keys(5, 3))
    agent.expect(near(ribs["r1:p1"]["at"], 540) and near(ribs["r1:tip"]["at"], 900)
                 and near(ribs["r1:p2.1"]["at"], 630)
                 and near(ribs["r1:p1.3"]["thickness"], 4), "the ribs follow a shorter wing")
    agent.undo()
    parameters = {p["name"]: p for p in agent.listed({"query": "parameters"}, "parameters")}
    wanted = {"HalfSpan": 1000, "TipLength": 40, "RibSpacing": 100, "RibThickness": 2,
              "SparDiameter": 12}
    agent.expect(all(near(parameters.get(name, {}).get("value"), value)
                     for name, value in wanted.items()),
                 f"the parameters are {sorted(parameters)}")
    agent.expect(any("HalfSpan * 0.6" in str(p.get("expression")) for p in parameters.values()),
                 "a panel's span keeps its formula")


def check_components(agent):
    """A component for each part, then all of it saved and opened."""
    # A new design has its root and an empty first component.
    before = {c["uid"] for c in agent.query({"query": "components"})["components"]}
    agent.edit("F2", lambda d: d.update(output="components"))
    info = agent.info()
    names = sorted([rib["name"] for rib in info["ribs"]]
                   + [member["name"] for one in info["spars"] for member in one["members"]])
    components = agent.query({"query": "components"})["components"]
    agent.expect(before <= {c["uid"] for c in components}
                 and sorted(c["name"] for c in components if c["uid"] not in before) == names,
                 f"the components are {[c['name'] for c in components]}")
    owners = [b.get("component") for b in agent.listed({"query": "bodies"}, "bodies")
              if b["uid"].startswith("F2.")]
    agent.expect(None not in owners and len(set(owners)) == 15, f"the bodies are in {owners}")

    agent.session.tool("document_save", {"document": agent.document,
                                         "path": "mcp-wing-structure.mitcad", "overwrite": True})
    opened = Agent(agent.session, agent.found, agent.session.tool(
        "document_open", {"path": "mcp-wing-structure.mitcad"})["document"])
    again = opened.info()

    def told(answer):
        return ([(r["key"], r["name"], r["uid"], r["thickness"], r["material"])
                 for r in answer["ribs"]],
                [(m["key"], m["name"], m["uid"]) for s in answer["spars"] for m in s["members"]],
                answer["counts"], answer["findings"], answer["unresolved"])
    agent.expect(told(again) == told(info), "opened again, the structure is another")
    statuses = {f["uid"]: f["status"] for f in opened.query({"query": "timeline"})["features"]}
    agent.expect(set(statuses.values()) == {"ok"}, f"opened again: {statuses}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    session = Session(args.cli, args.work, "mitcad-mcp-wing-structure-test")
    found = Findings()
    agent = Agent(session, found)
    check_reference(agent)
    agent.command({"cmd": "add_parameter", "name": "HalfSpan", "expression": "1000 mm"})
    agent.command({"cmd": "add_feature", "def": WING})
    check_sections(agent)
    agent.command({"cmd": "add_feature", "def": STRUCTURE})
    check_parts(agent)
    check_edits(agent)
    check_fit(agent)
    check_wing_edits(agent)
    check_components(agent)
    session.close()
    found.close("a wing with eleven ribs and two spars made, looked at and edited")


if __name__ == "__main__":
    main()
