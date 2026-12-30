# SPDX-License-Identifier: MIT
"""Leading and trailing edge stock of a Wing Structure (mitcad#7785) with the
real kernel, on the design of wing_parts.py.

- `fitted`: a fitted leading and a triangular trailing member over both
  panels. Each body is the piece of the wing in front of or behind its seat
  (the volume from the airfoils' formulas, all of it inside the wing), the
  ribs end at the fit clearance from it, and each rib has the volume of what
  is left of its section. A smaller setback given by hand changes nothing, a
  larger one counts alone.
- `edited`: a wider strip moves the ribs' ends and not the outline; another
  root airfoil and dihedral are followed.
- `bars`: a rectangular, a round and a sketched member stay inside the wing
  and clear of the ribs; the machining allowance is on the blank alone.
- `conflicts`: stock in a spar and two members that meet with different depths
  are told; stock deeper than the chord is refused.

  python3 wing-edge-stock-test.py --cli <mitcad-cli> --work <folder> [--case NAME]
"""

import argparse
import math

from reported_designs import check
from wing_parts import (EDGE, PLACES, RIBS, WHOLE, ask_inside, between, boxes, check_clean, check_inside, held, kinds,
                        overlaps, part, refused, rib, set_value, slab, started, structure_definition, volumes, wing)
from wing_shapes import again, check_near, check_sound, run_cases, simpson

FIT = 0.1
LEADING = [part(EDGE, 1, 1), part(EDGE, 1, 2)]
TRAILING = [part(EDGE, 2, 1), part(EDGE, 2, 2)]


def member(number, side, section, **fields):
    return {"id": f"e{number}", "side": side, "section": section, "start": WHOLE[0], "end": WHOLE[1],
            "clearance": FIT, "material": "wood_balsa", **fields}


FITTED = [member(1, "leading", {"type": "fitted", "width": "LeadingWidth = 12 mm"}),
          member(2, "trailing", {"type": "triangular", "width": "TrailingWidth = 25 mm"})]


def rib_volume(shape, key, front, back):
    """Of a flat rib between two distances from its section's ends, before
    the spars' openings."""
    z = PLACES[key]
    return 2.0 * between(shape, z, front, shape.chord(z) - back)


def measure(s, key):
    """Asks for all that `look` reads."""
    s.query(f"{key} volumes", "bodies", volumes=True)
    s.query(f"{key} info", "wing_structure_info", uid="F2")
    s.query(f"{key} overlaps", "interference",
            bodies=[*LEADING, *TRAILING, *map(rib, RIBS), "F2.b1001", "F2.b1002", "F2.b2001", "F2.b2002"])
    for name in ("root", "p1.2", "p1", "p2.1", "tip"):
        for side, bodies in (("front", LEADING), ("back", TRAILING)):
            s.query(f"{key} {side} {name}", "minimum_distance", first=[{"body": b} for b in bodies],
                    second=[{"body": rib(name)}])


def look(a, key, shape, front, back, bare):
    """The members, their contact with the ribs, and the ribs' volumes less
    what the same ribs lost to the spars without stock (`bare`)."""
    volume = volumes(a[f"{key} volumes"])
    check_clean(a[f"{key} info"], key)
    check(overlaps(a[f"{key} overlaps"]) == {}, f"{key}: overlaps {overlaps(a[f'{key} overlaps'])}")
    for panel in (0, 1):
        wanted = slab(shape, panel, None, lambda z: front)
        check_near(volume[LEADING[panel]], wanted, 1e-3 * wanted, f"{key}: the leading member of panel {panel + 1}")
        wanted = slab(shape, panel, lambda z: shape.chord(z) - back, None)
        check_near(volume[TRAILING[panel]], wanted, 1e-3 * wanted, f"{key}: the trailing member of panel {panel + 1}")
    for name in ("root", "p1.2", "p1", "p2.1", "tip"):
        for side in ("front", "back"):
            check_near(a[f"{key} {side} {name}"]["distance"], FIT, 0.01, f"{key}: the {side} fit of the rib {name}")
    for name in RIBS:
        # The openings are the same with stock and without.
        openings = 2.0 * shape.area(PLACES[name]) - bare[rib(name)]
        wanted = rib_volume(shape, name, front + FIT, back + FIT) - openings
        check_near(volume[rib(name)], wanted, 4e-3 * wanted, f"{key}: the rib {name}")
    return volume


def fitted(cli, work):
    s = started()
    s.query("bare", "bodies", volumes=True)
    # The ribs' names are in the design by now, the stock's are new.
    s.edit("F2", {**again(structure_definition()), "edges": FITTED})
    s.good("F2")
    measure(s, "made")
    ask_inside(s, "in the wing", LEADING + TRAILING)
    s.sound("sound", LEADING + TRAILING + [rib("root"), rib("p1"), rib("tip")])
    # Setbacks by hand: less than the stock needs, and more.
    for key, setback in (("small", 5), ("large", 20)):
        definition = again(structure_definition(edges=FITTED))
        definition["ribs"][0]["leading_edge_setback"] = setback
        s.edit("F2", definition)
        s.query(key, "bodies", volumes=True)
        s.query(f"{key} gap", "minimum_distance", first=[{"body": LEADING[0]}], second=[{"body": rib("p1.2")}])
        s.undo()
    a = s.run(cli, work, "fitted")
    shape, bare = wing(), volumes(a["bare"])
    volume = look(a, "made", shape, 12.0, 25.0, bare)
    check_inside(work, "in the wing", LEADING + TRAILING, shape)
    check_sound(a["sound"], 7, "edge stock and its ribs")
    small, large = volumes(a["small"]), volumes(a["large"])
    check(all(abs(small[rib(k)] - volume[rib(k)]) < 1e-6 * volume[rib(k)] for k in RIBS),
          "a setback smaller than the stock changes the ribs")
    for key in ("p1.1", "p1.2", "p1.3"):
        cut = 2.0 * between(shape, PLACES[key], 12.0 + FIT, 20.0)
        check_near(volume[rib(key)] - large[rib(key)], cut, 0.02 * cut, f"a setback of 20 mm at the rib {key}")
    check_near(a["large gap"]["distance"], 8.0, 0.05, "the gap that a larger setback leaves")
    stock = a["made info"]["edges"]
    check([e["id"] for e in stock] == ["e1", "e2"] and [m["uid"] for m in stock[0]["members"]] == LEADING
          and stock[1]["members"][0]["name"].startswith("Trailing Edge"), f"the stock told: {stock}")


def edited(cli, work):
    s = started()
    s.query("bare", "bodies", volumes=True)
    s.undo()
    s.add(structure_definition(edges=FITTED))
    s.query("before", "bodies", volumes=True, bbox=True)
    set_value(s, "LeadingWidth", "18 mm")
    measure(s, "wider")
    s.query("after", "bodies", volumes=True, bbox=True)
    s.cmd("edit_wing_sections", uid="F1", op="rename", section="p1", name="Center")
    set_value(s, "OuterDihedral", "4 deg")
    s.good("F2")
    s.query("dihedral info", "wing_structure_info", uid="F2")
    s.query("dihedral gap", "minimum_distance", first=[{"body": LEADING[1]}], second=[{"body": rib("p2.1")}])
    a = s.run(cli, work, "edited")
    look(a, "wider", wing(), 18.0, 25.0, volumes(a["bare"]))
    before, after = (boxes(a[key]) for key in ("before", "after"))
    for body in ("F1.b0", LEADING[0], LEADING[1]):
        check_near(after[body]["min"][0], before[body]["min"][0], 1e-3, f"the leading edge of {body}")
    for name in ("p1.1", "p1.3", "p2.2"):
        moved = after[rib(name)]["min"][0] - before[rib(name)]["min"][0]
        # The outer panel is twisted: the rib's front is square to its chord,
        # 1.3 degrees off the vertical.
        check_near(moved, 6.0, 0.06 if name == "p2.2" else 0.02, f"the front end of the rib {name}")
    check_clean(a["dihedral info"], "another dihedral")
    check_near(a["dihedral gap"]["distance"], FIT, 0.01, "the fit after another dihedral")


def bars(cli, work):
    # Each as high as the root's section is over its seat, so that nothing of
    # the wing is missing in front of the ribs.
    disk = [(11 - 11 * math.cos(math.tau * i / 180), -11 * math.sin(math.tau * i / 180)) for i in range(180)]
    sections = {"rectangle": ({"type": "rectangle", "width": 8, "height": 20}, "bar",
                              [(-1, -10), (8, -10), (8, 10), (-1, 10)]),
                "round": ({"type": "round", "diameter": 22}, "rod", disk),
                "sketch": ({"type": "sketch", "profile": {
                    "sketch": "F2", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}}, "block",
                    [(-2, -10), (9, -10), (9, 10), (-2, 10)])}
    s, shape = started(), wing()
    s.undo()
    # A closed profile from in front of the nose 9 mm into the wing.
    s.cmd("sketch.create", plane="xy")
    s.cmd("sketch.add_rectangle", sketch="F2", corner=[-2, -10], width=11, height=20)
    for key, (section, _, _) in sections.items():
        stock = [member(1, "leading", section, machining_allowance=1.5)]
        s.add(structure_definition(edges=stock))
        s.good("F3")
        bodies = [b.replace("F2.", "F3.") for b in LEADING]
        ribs = [rib(name).replace("F2.", "F3.") for name in RIBS]
        s.query(f"{key} volumes", "bodies", volumes=True)
        s.query(f"{key} info", "wing_structure_info", uid="F3")
        s.query(f"{key} overlaps", "interference", bodies=bodies + ribs)
        ask_inside(s, key, bodies)
        s.sound(f"{key} sound", [*bodies, ribs[1]])
        s.undo()
    a = s.run(cli, work, "bars")
    for key, (section, form, outline) in sections.items():
        volume = volumes(a[f"{key} volumes"])
        bodies = [b.replace("F2.", "F3.") for b in LEADING]
        check_inside(work, key, bodies, shape)
        check(overlaps(a[f"{key} overlaps"]) == {}, f"{key}: overlaps {overlaps(a[f'{key} overlaps'])}")
        check_sound(a[f"{key} sound"], 3, f"a {key} member")
        stock = a[f"{key} info"]["edges"][0]["members"][0]["stock"]
        check(stock["form"] == form, f"{key}: the stock is {stock}")
        # The blank has the allowance on every side.
        if key == "rectangle":
            check_near(stock["width"], 8.0 + 3.0, 1e-6, "the blank's width")
            check_near(stock["height"], 20.0 + 3.0, 1e-6, "the blank's height")
        elif key == "round":
            check_near(stock["diameter"], 22.0 + 3.0, 1e-6, "the blank's diameter")
        # What the wing and the section have in common, all along.
        wanted = simpson(lambda z, outline=outline: held(shape, z, outline), 0.0, 400.0, 4)
        check_near(volume[bodies[0]], wanted, 3e-3 * wanted, f"{key}: the member of the inner panel")


def conflicts(cli, work):
    s = started()
    definition = again(structure_definition())
    through = [member(1, "leading", {"type": "fitted", "width": 95})]
    s.query("spar", "wing_structure_info", uid="F2", **{"def": {**definition, "edges": through}})
    halves = [{**member(1, "leading", {"type": "fitted", "width": 10}), "end": {"panel": "p1", "at_ratio": 1}},
              {**member(3, "leading", {"type": "fitted", "width": 16}), "start": {"panel": "p2", "at_ratio": 0}}]
    s.query("step", "wing_structure_info", uid="F2", **{"def": {**definition, "edges": halves}})
    s.query("before", "bodies", volumes=True)
    refused(s, {**definition, "edges": [member(1, "leading", {"type": "fitted", "width": 400})]},
            "use a smaller width")
    refused(s, {**definition, "edges": [member(1, "leading", {"type": "triangular", "width": 10})]},
            "triangular stock is for a trailing edge")
    s.query("after", "bodies", volumes=True)
    a = s.run(cli, work, "conflicts")
    found = kinds(a["spar"], "edge_conflict")
    check(found and all(f["places"] and "spar" in f["message"].lower() for f in found),
          f"stock over the main spar: {a['spar'].get('findings') or a['spar']}")
    found = kinds(a["step"], "edge_conflict")
    check(any("different depths" in f["message"] and abs(f["amount"] - 6.0) < 1e-6 and f["parts"] == ["e1", "e3"]
              for f in found),
          f"members of 10 and 16 mm: {a['step'].get('findings') or a['step']}")
    check(volumes(a["before"]) == volumes(a["after"]), "a refused edit changes a body")


CASES = (fitted, edited, bars, conflicts)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", help="only this one (more than once: these)")
    run_cases(CASES, parser.parse_args())


if __name__ == "__main__":
    main()
