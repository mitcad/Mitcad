# SPDX-License-Identifier: MIT
"""A wing with all of its parts, saved, opened again and edited (mitcad#7785),
with the real kernel, on the design of wing_parts.py.

Leading stock, a D-box to the main spar, lightened ribs, a joint between the
panels and an aileron in one structure. A layer on a rib, a material, a name and
the list of parts lie on it. The design opened again has the same bodies,
parameters, findings and list; a longer root chord then changes the parts and
keeps the layer, the name, the material, the bodies' numbers and the marks, and
the aircraft study linked to the structure has the new chord and mass; undo
gives back what was there. Each part as a component is saved and followed
the same way.

  python3 wing-production-reopened-test.py --cli <mitcad-cli> --work <folder> [--case NAME]
"""

import argparse
import math
import os

from reported_designs import check
from wing_parts import CONTROL, EDGE, JOINT, SKIN, WHOLE, overlaps, part, rib, set_value, started, volumes
from wing_shapes import Steps, check_near, run_cases

EVERYTHING = {
    "edges": [{"id": "e1", "side": "leading", "section": {"type": "fitted", "width": "LeadingWidth = 10 mm"},
               "start": WHOLE[0], "end": WHOLE[1], "clearance": 0.1, "material": "wood_balsa"}],
    "skins": [{"id": "k1", "name": "D-Box", "sides": "upper", "start": {"ratio": 0.1}, "end": {"spar": "s1"},
               "thickness": "SkinThickness = 1 mm", "material": "wood_balsa"}],
    "lightening": [{"id": "l1", "shape": {"type": "round"}, "edge_width": 5, "web_width": 6, "ribs": ["r1"],
                    "chord_end_ratio": 0.6}],
    "joints": [{"id": "j1", "at": "p1", "form": "angled", "section": {"type": "rod", "diameter": 6},
                "chord_ratio": "45 %", "inner_depth": 60, "outer_depth": 60, "clearance": 0.1, "material": "steel"}],
    "controls": [{"id": "c1", "kind": "aileron", "start": {"panel": "p2", "at_ratio": "20 %"},
                  "end": {"panel": "p2", "at_ratio": "90 %"}, "hinge_ratio": "75 %", "gap": 1, "end_clearance": 2,
                  "material": "wood_balsa"}]}
PARTS = [part(EDGE, 1, 1), part(EDGE, 1, 2), part(SKIN, 1, 1, 1), part(SKIN, 1, 2, 1), part(JOINT, 1, 0),
         part(CONTROL, 1, 2)]
DOUBLED = rib("p1.2")


def ask(s, key):
    s.query(f"{key} bodies", "bodies", volumes=True)
    s.query(f"{key} list", "wing_production", uid="F2")
    s.query(f"{key} info", "wing_structure_info", uid="F2")
    s.query(f"{key} parameters", "parameters")
    s.query(f"{key} timeline", "timeline")


def flown(answer):
    """The root's chord, the names of the control surfaces and the mass that
    the aircraft study has of its linked wing."""
    wing = answer["surfaces"][0]
    root = next(one["chord"] for one in wing["stations"] if one["at"] == 0)
    return round(root, 1), [one["name"] for one in answer["controls"]], answer["balance"]["mass"]


def told(a, key):
    """What must be the same: the bodies with their names and materials, the
    marks, what does not fit and the state of the features."""
    parts = {p["mark"]: (p["body"], p["name"], p["material"], p["side"], p["output"]) for p in a[f"{key} list"]["parts"]}
    findings = [(f["kind"], f.get("rib")) for f in a[f"{key} info"]["findings"]]
    return parts, findings, [(f["uid"], f["status"]) for f in a[f"{key} timeline"]["features"]]


def parameters(answer):
    rows = answer["parameters"] if isinstance(answer, dict) else answer
    return {p["name"]: (p["expression"], round(p["value"], 9)) for p in rows}


def reopened(cli, work):
    os.makedirs(os.path.join(work, "parts"), exist_ok=True)
    s = started(**EVERYTHING)
    s.good("F2")
    # A rib of 2 mm gets 1 mm more on its inner face.
    s.add({"type": "extrude", "profile_face": {"body": DOUBLED, "face": f"F2:inner({DOUBLED[4:]})"},
           "extent": {"type": "distance", "distance": 1}, "operation": "join", "participants": [DOUBLED]})
    s.good("Extrude1")
    s.cmd("rename_body", uid=PARTS[0], name="Nose Strip")
    s.cmd("set_body_material", uid=PARTS[2], material="plywood_birch")
    s.cmd("add_simulation_study", kind="aerodynamics", bodies=[rib("root")],
          aerodynamics={"surfaces": [{"name": "Wing", "role": "wing", "wing": "F2", "mirror": True}], "speed": 10})
    s.query("made aircraft", "simulation_surfaces", study="Aircraft1")
    ask(s, "made")
    a = s.run(cli, work, "made", save="wing.mitcad")
    volume = volumes(a["made bodies"])
    check(set(PARTS) <= set(volume), f"the parts are {sorted(volume)}")
    parts, findings, features = told(a, "made")
    aircraft = flown(a["made aircraft"])
    check(aircraft[:2] == (300.0, ["Aileron"]), f"the linked aircraft: {aircraft}")
    check(all(status != "error" for _, status in features), f"the features: {features}")
    check(parts["E1-P1-L"][1] == "Nose Strip" and parts["K1-P1-UPPER-L"][2] == "plywood_birch", f"the parts: {parts}")

    s = Steps()
    ask(s, "opened")
    # Longer by a tenth: the edit goes through everything.
    set_value(s, "RootChord", "330 mm")
    s.good("Extrude1")
    ask(s, "edited")
    s.query("edited aircraft", "simulation_surfaces", study="Aircraft1")
    s.told("files", "export_wing_production", uid="F2", directory="parts", replace=True)
    s.query("overlaps", "interference", bodies=[*PARTS, rib("p1.1"), rib("p1"),rib("p2.1"), "F2.b1001", "F2.b1002"])
    s.undo()
    ask(s, "undone")
    s.query("undone aircraft", "simulation_surfaces", study="Aircraft1")
    set_value(s, "SkinThickness", "1.5 mm")
    s.good("F2")
    set_value(s, "LeadingWidth", "14 mm")
    s.good("F2")
    s.good("Extrude1")
    a = s.run(cli, work, "opened", design="wing.mitcad", save="again.mitcad")
    for key in ("opened", "undone"):
        check(told(a, key) == (parts, findings, features), f"{key}, the wing is another")
        now = volumes(a[f"{key} bodies"])
        check(set(now) == set(volume), f"{key}: the bodies {sorted(set(now) ^ set(volume))}")
        for uid, was in volume.items():
            check_near(now[uid], was, 1e-6 * was, f"{key}: the volume of {uid}")
    chord, controls, mass = flown(a["edited aircraft"])
    check((chord, controls) == (330.0, ["Aileron"]) and mass > aircraft[2], f"the aircraft of a longer root chord: "
          f"{chord}, {controls}, {mass} kg after {aircraft[2]}")
    back = flown(a["undone aircraft"])
    check(back[:2] == aircraft[:2] and math.isclose(back[2], aircraft[2], rel_tol=1e-6), f"undone, it is {back}")
    after, _, states = told(a, "edited")
    check(after == parts, f"a longer root chord changes the parts: {sorted(set(after.items()) ^ set(parts.items()))}")
    check(states == features, f"a longer root chord: {states}")
    now = volumes(a["edited bodies"])
    check(now[DOUBLED] > volume[DOUBLED] and now[PARTS[2]] > volume[PARTS[2]], "the parts do not follow the wing")
    check(now[rib("tip")] == volume[rib("tip")] or math.isclose(now[rib("tip")], volume[rib("tip")], rel_tol=1e-6),
          "the tip's rib changes with the root")
    check(len(a["files"]["files"]) == len(parts) + 1, f"{len(a['files']['files'])} files of {len(parts)} parts")
    check(overlaps(a["overlaps"]) == {}, f"after the edit: overlaps {overlaps(a['overlaps'])}")

    s = Steps()
    ask(s, "last")
    a = s.run(cli, work, "last", design="again.mitcad")
    values = parameters(a["last parameters"])
    check(values["SkinThickness"][1] == 1.5 and values["LeadingWidth"][1] == 14.0, f"the parameters: {values}")
    check(told(a, "last")[0].keys() == parts.keys(), "saved after the edits, the parts are others")


def components(cli, work):
    s = started(output="components", **EVERYTHING)
    s.good("F2")
    s.query("components", "components")
    s.query("list", "wing_production", uid="F2")
    a = s.run(cli, work, "components", save="components.mitcad")
    names = {c["name"] for c in a["components"]["components"]}
    check({p["name"] for p in a["list"]["parts"]} <= names, f"the components are {sorted(names)}")
    s = Steps()
    set_value(s, "RibSpacing", "150 mm")
    s.good("F2")
    s.query("components", "components")
    s.query("list", "wing_production", uid="F2")
    s.undo()
    s.query("undone", "components")
    b = s.run(cli, work, "components-opened", design="components.mitcad")
    left = {c["name"] for c in b["components"]["components"]}
    parts = {p["name"] for p in b["list"]["parts"]}
    check(parts <= left and len(left) < len(names), f"wider spacing: the components are {sorted(left)}")
    check(b["undone"] == a["components"], "undone, the components are others")


CASES = (reopened, components)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", help="only this one (more than once: these)")
    run_cases(CASES, parser.parse_args())


if __name__ == "__main__":
    main()
