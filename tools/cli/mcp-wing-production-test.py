# SPDX-License-Identifier: MIT
"""An agent builds a wing's skins, stock, joints and control surfaces through
MCP, looks at them, edits them and reads the list of parts, with the real
kernel (mitcad#7785).

    python3 mcp-wing-production-test.py --cli <mitcad-cli> --work <folder>

- The reference tells an agent of the query, the commands and the fields.
- Edge stock, a skin, lightening openings, a joint and an aileron are added to
  a structure that has none, one edit after another, each looked at and none
  changing what the wing itself is.
- Values are parameters of the design, under the names given and with
  formulas; undo takes an edit back whole.
- What does not fit is told before anything is made; a wrong value and an
  unknown field are refused, and leave the design as it was.
- The list of parts and the nests follow an edit; saved and opened, the design
  is the same.
"""

import argparse
import json

from wing_mcp import Design, Findings, Session
from wing_parts import CONTROL, EDGE, JOINT, SKIN, WHOLE, part, structure_definition, wing_definition


def near(value, wanted, by=1e-6):
    return isinstance(value, (int, float)) and abs(value - wanted) <= by


# Each list that an edit adds, the bodies it makes and the slot of a value.
ADDED = [
    ("edges", [{"id": "e1", "side": "trailing", "section": {"type": "triangular", "width": "StripWidth = 20 mm"},
                "start": WHOLE[0], "end": WHOLE[1], "clearance": "0.1 mm", "material": "wood_balsa"}],
     [part(EDGE, 1, 1), part(EDGE, 1, 2)]),
    ("skins", [{"id": "k1", "name": "D-Box", "end": {"spar": "s1"}, "thickness": "SkinThickness = 1 mm",
                "material": "wood_balsa"}], [part(SKIN, 1, 1), part(SKIN, 1, 2)]),
    ("lightening", [{"id": "l1", "shape": {"type": "round"}, "edge_width": "5 mm",
                     "web_width": "RibThickness * 3"}], []),
    ("joints", [{"id": "j1", "at": "p1", "section": {"type": "rod", "diameter": "6 mm"}, "form": "angled",
                 "chord_ratio": "45 %", "inner_depth": "JoinerDepth = 50 mm", "outer_depth": "JoinerDepth",
                 "clearance": "0.1 mm", "material": "steel"}], [part(JOINT, 1, 0)]),
    ("controls", [{"id": "c1", "kind": "aileron", "start": {"panel": "p2", "at_ratio": "20 %"},
                   "end": {"panel": "p2", "at_ratio": "90 %"}, "hinge_ratio": "75 %", "gap": "1 mm",
                   "end_clearance": "2 mm", "material": "wood_balsa"}], [part(CONTROL, 1, 2)])]


class Agent(Design):
    def __init__(self, session, found, document=None):
        super().__init__(session, document)
        self.found = found

    def expect(self, condition, message):
        return self.found.expect(condition, message)

    def definition(self):
        return self.query({"query": "feature", "uid": "F2"})["def"]

    def info(self, **fields):
        return self.query({"query": "wing_structure_info", "uid": "F2", **fields})

    def edit(self, change):
        definition = self.definition()
        change(definition)
        return self.command({"cmd": "edit_feature", "uid": "F2", "def": definition})

    def volumes(self):
        return {b["uid"]: b["volume"] for b in self.listed({"query": "bodies", "volumes": True}, "bodies")}

    def production(self, when):
        """The list of parts; what the structure says when it cannot be made."""
        rows = self.query({"query": "timeline"})["features"]
        broken = [row for row in rows if row["status"] == "error"]
        if not self.expect(not broken, f"{when}: {json.dumps(broken)}"):
            # Nothing after it can be looked at.
            self.found.close(when)
        return self.query({"query": "wing_production", "uid": "F2"})


def check_reference(agent):
    session = agent.session
    for kind, name in (("query", "wing_production"), ("command", "nest_wing_production"), ("feature", "wing_structure")):
        error, answer = session.call("model_reference", {kind: name})
        agent.expect(not error and answer, f"no {kind} {name} in the reference: {answer}")
    guide = json.dumps(session.tool("model_reference", {"guide": "choosing-features"}))
    agent.expect("wing_production" in guide, "the guide does not tell of the list of parts")


def check_added(agent):
    """One list after another, as an agent works."""
    before = agent.volumes()
    for name, value, bodies in ADDED:
        made = agent.edit(lambda d, name=name, value=value: d.update({name: value}))
        if not agent.expect(not made.get("error"), f"{name}: the structure fails: {made.get('error')}"):
            # Nothing after it can be looked at.
            agent.found.close(name)
        now, info = agent.volumes(), agent.info()
        agent.expect(set(bodies) <= set(now), f"{name}: no {set(bodies) - set(now)} in {sorted(now)}: {made}")
        agent.expect(not info.get("error"), f"{name}: {info.get('error')}")
        if bodies:
            told = {m["uid"] for one in info.get(name, []) for m in one["members"]}
            agent.expect(set(bodies) == told, f"{name}: the answer tells of {told}")
        agent.expect(near(now["F1.b0"], before["F1.b0"], 1e-3), f"{name} changes the wing")
    agent.expect(info["counts"].get("lightening", 0) > 0, f"no lightening openings: {info['counts']}")
    parameters = {p["name"]: p for p in agent.listed({"query": "parameters"}, "parameters")}
    for name, value in (("StripWidth", 20), ("SkinThickness", 1), ("JoinerDepth", 50)):
        agent.expect(near(parameters.get(name, {}).get("value"), value), f"the parameter {name}: {parameters.get(name)}")
    agent.expect(any("RibThickness * 3" in str(p.get("expression")) for p in parameters.values()),
                 "the web width lost its formula")
    # The last step is the aileron alone.
    after = agent.definition()
    agent.undo()
    agent.expect("controls" not in agent.definition() and part(CONTROL, 1, 2) not in agent.volumes(),
                 "undo leaves the aileron")
    agent.command({"cmd": "redo"})
    agent.expect(agent.definition() == after, "redo gives another definition")


def check_refused(agent):
    before = agent.state()
    definition = agent.definition()
    asked = json.loads(json.dumps(definition))
    # The tube at 30 % has a bore of 8 mm: a thinner rod would go into it.
    asked["joints"][0].update(chord_ratio="30 %", section={"type": "rod", "diameter": "9 mm"})
    kinds = {f["kind"] for f in agent.info(**{"def": asked})["findings"]}
    agent.expect("joiner_fit" in kinds, f"a joiner in the main spar: {kinds}")
    for words, change in (
            ("the skin leaves no room", lambda d: d["skins"][0].update(thickness="25 mm")),
            ("a joiner must go into both sides", lambda d: d["joints"][0].update(inner_depth=0)),
            ("strength", lambda d: d["skins"][0].update(strength="5 mm")),
            ("a spar that the structure does not have", lambda d: d["skins"][0].update(end={"spar": "s7"}))):
        wrong = json.loads(json.dumps(definition))
        change(wrong)
        error, content = agent.attempt({"cmd": "edit_feature", "uid": "F2", "def": wrong})
        agent.expect(error and words in json.dumps(content), f"not refused with “{words}”: {json.dumps(content)[:600]}")
    agent.expect(agent.state() == before, "a refused edit changes the design")


def check_production(agent):
    listed = agent.production("the aileron made again")
    parts = {p["mark"]: p for p in listed["parts"]}
    agent.expect(len(parts) == len(listed["parts"]) == len(agent.volumes()) - 1, f"the parts: {sorted(parts)}")
    nested = agent.command({"cmd": "nest_wing_production", "uid": "F2", "width": "1000 mm", "height": 300})
    agent.expect(sorted(m for n in nested["nests"] for m in n["marks"])
                 == sorted(m for g in listed["groups"] for m in g["marks"]), f"the nests: {nested}")
    agent.command({"cmd": "set_parameter", "name": "SkinThickness", "expression": "1.5 mm"})
    again = {p["mark"]: p for p in agent.production("a thicker skin")["parts"]}
    agent.expect(set(again) == set(parts), "a thicker skin changes the marks")
    skin = "K1-P1-L"
    agent.expect(near(again[skin]["thickness"], 1.5) and again[skin]["mass"] > 1.3 * parts[skin]["mass"],
                 f"the thicker skin: {again.get(skin)}")
    agent.undo()


def check_reopened(agent):
    path = "mcp-wing-production.mitcad"
    agent.session.tool("document_save", {"document": agent.document, "path": path, "overwrite": True})
    opened = Agent(agent.session, agent.found, agent.session.tool("document_open", {"path": path})["document"])
    agent.expect(opened.definition() == agent.definition(), "opened again, the definition is another")
    agent.expect(opened.production("opened again")["parts"] == agent.production("saved")["parts"],
                 "opened again, the parts are others")
    statuses = {f["uid"]: f["status"] for f in opened.query({"query": "timeline"})["features"]}
    agent.expect("error" not in statuses.values(), f"opened again: {statuses}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    session = Session(args.cli, args.work, "mitcad-mcp-wing-production-test")
    found = Findings()
    agent = Agent(session, found)
    check_reference(agent)
    agent.command({"cmd": "add_feature", "def": wing_definition()})
    agent.command({"cmd": "add_feature", "def": structure_definition()})
    check_added(agent)
    check_refused(agent)
    check_production(agent)
    check_reopened(agent)
    session.close()
    found.close("a wing's parts made, looked at, listed and edited by an agent")


if __name__ == "__main__":
    main()
