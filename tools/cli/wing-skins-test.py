# SPDX-License-Identifier: MIT
"""Sheeting, D-boxes and hollow shells of a Wing Structure (mitcad#7785) with
the real kernel, on the design of wing_parts.py.

- `sheets`: 1.5 mm above and 1 mm below. Both lie inside the wing with their
  outer faces on its surface, as thick as asked square to it; the ribs touch
  them without a gap or an overlap, and are those of an allowance of the same
  size, which makes no body and is not added to the sheets.
- `dbox`: sheeting from the nose to the main spar follows the spar, and the
  flat ribs have a seat for it and the full section behind it.
- `shell`: one hollow closed body over both panels with the wing's own outer
  size; twice the thickness is about twice the material.
- `refusals`: a sheet thicker than the wing is refused in words, and nothing
  changes.

  python3 wing-skins-test.py --cli <mitcad-cli> --work <folder> [--case NAME]
"""

import argparse
import math

from reported_designs import check
from wing_parts import (DIHEDRALS, RIBS, SKIN, SPANS, ask_inside, boxes, check_clean, check_inside, overlaps, part,
                        refused, rib, set_value, started, structure_definition, volumes, wing)
from wing_shapes import again, check_near, check_sound, run_cases, simpson

UPPER = [part(SKIN, 1, panel, 1) for panel in (1, 2)]
LOWER = [part(SKIN, 2, panel, 2) for panel in (1, 2)]
SHEETS = [{"id": "k1", "name": "Top", "sides": "upper", "thickness": "TopSkin = 1.5 mm", "material": "wood_balsa"},
          {"id": "k2", "name": "Bottom", "sides": "lower", "thickness": "BottomSkin = 1 mm", "material": "wood_balsa"}]


def following(**fields):
    """The structure with ribs that follow the wing across their thickness."""
    made = structure_definition(**fields)
    made["ribs"][0]["mode"] = "conforming"
    return made


def length(shape, z, side):
    """Of the wing's section along its upper (0) or lower (1) surface."""
    points = shape.section(z)[side]
    return sum(math.dist(a, b) for a, b in zip(points, points[1:]))


def surface(shape, panel, side):
    """The area of one surface of a panel."""
    first = sum(SPANS[:panel])
    flat = simpson(lambda z: length(shape, z, side), first, first + SPANS[panel], 4)
    return flat / math.cos(math.radians(DIHEDRALS[panel]))


def sheets(cli, work):
    s = started()
    s.undo()
    s.add(following(skins=SHEETS))
    s.good("F2")
    s.query("volumes", "bodies", volumes=True)
    s.query("info", "wing_structure_info", uid="F2")
    ask_inside(s, "sheets", UPPER + LOWER)
    s.query("overlaps", "interference", bodies=[*UPPER, *LOWER, *map(rib, ("p1.2", "p1", "p2.1", "tip"))])
    for name, bodies in (("upper", UPPER), ("lower", LOWER)):
        for panel, body in enumerate(bodies, 1):
            # The first panel's faces have no panel in their names.
            face = f"F1:{name}" + ("" if panel == 1 else f"(p{panel})")
            s.query(f"{name} {panel}", "minimum_distance", first=[{"body": "F1.b0", "face": face}],
                    second=[{"body": body, "face": f"F2:inside({body[4:]})"}])
        for key in ("p1.2", "p2.1"):
            s.query(f"{name} contact {key}", "minimum_distance", first=[{"body": b} for b in bodies],
                    second=[{"body": rib(key)}])
    s.sound("sound", [UPPER[1], LOWER[1], rib("p1")])
    # The same room without a body, then both: never twice.
    room = {"upper_allowance": 1.5, "lower_allowance": 1}
    made = again(following(skins=SHEETS))
    s.edit("F2", {**made, "skin": room})
    s.query("both", "bodies", volumes=True)
    s.undo()
    s.edit("F2", {**{k: v for k, v in made.items() if k != "skins"}, "skin": room})
    s.query("room", "bodies", volumes=True)
    s.undo()
    set_value(s, "TopSkin", "2.5 mm")
    # To the rib's upper edge: its nose is nearer, under the lower sheet.
    s.query("thicker", "minimum_distance", first=[{"body": "F1.b0", "face": "F1:upper"}],
            second=[{"body": rib("p1.2"), "face": f"F2:upper({RIBS['p1.2']})"}])
    s.query("thicker volumes", "bodies", volumes=True)
    a = s.run(cli, work, "sheets")
    shape, volume = wing(), volumes(a["volumes"])
    check_clean(a["info"], "sheeting")
    check_inside(work, "sheets", UPPER + LOWER, shape)
    # A rib that follows the wing over its bend at the station goes straight
    # through the last two tenths of a millimeter: a hundredth of a millimeter
    # on 480 mm2 of the sheet.
    found = overlaps(a["overlaps"], 4.0)
    check(found == {}, f"sheeting: overlaps {found}")
    check_sound(a["sound"], 3, "sheeting and its ribs")
    for side, (name, bodies, thick) in enumerate((("upper", UPPER, 1.5), ("lower", LOWER, 1.0))):
        for panel, body in enumerate(bodies):
            # The same bend: the outer panel's sheet meets the inner one's in
            # one line, which is a little nearer to the surface.
            check_near(a[f"{name} {panel + 1}"]["distance"], thick, 0.003 if panel == 0 else 0.015,
                       f"the {name} sheet of panel {panel + 1}")
            wanted = thick * surface(shape, panel, side)
            check_near(volume[body], wanted, 0.025 * wanted, f"the volume of the {name} sheet of panel {panel + 1}")
        for key in ("p1.2", "p2.1"):
            check_near(a[f"{name} contact {key}"]["distance"], 0.0, 0.003, f"the {name} sheet at the rib {key}")
    both, room = volumes(a["both"]), volumes(a["room"])
    for key in RIBS:
        for told, other in (("the sheets and an allowance", both), ("an allowance alone", room)):
            check_near(other[rib(key)], volume[rib(key)], 1e-3 * volume[rib(key)], f"the rib {key} under {told}")
    check(set(volume) - set(room) == {*UPPER, *LOWER}, "an allowance alone makes bodies")
    check_near(a["thicker"]["distance"], 2.5, 0.01, "the ribs under a thicker sheet")
    check(volumes(a["thicker volumes"])["F1.b0"] == volume["F1.b0"], "a thicker sheet changes the wing")


def dbox(cli, work):
    skins = [{"id": "k1", "name": "D-Box", "end": {"spar": "s1"}, "thickness": 1.5, "material": "wood_balsa"}]
    bodies = [part(SKIN, 1, 1), part(SKIN, 1, 2)]
    s = started(skins=skins)
    s.good("F2")

    def ask(key):
        s.query(f"{key} volumes", "bodies", volumes=True, bbox=True)
        s.query(f"{key} info", "wing_structure_info", uid="F2")
        s.query(f"{key} overlaps", "interference", bodies=[*bodies, *map(rib, RIBS), "F2.b1001", "F2.b1002"])
        s.query(f"{key} contact", "minimum_distance", first=[{"body": bodies[0]}], second=[{"body": rib("p1.2")}])
    ask("made")
    ask_inside(s, "D-box", bodies)
    s.sound("sound", [*bodies, rib("p1.2")])
    set_value(s, "SparPlace", "0.40")
    ask("moved")
    a = s.run(cli, work, "dbox")
    volume = volumes(a["made volumes"])
    check_inside(work, "D-box", bodies, wing())
    check_sound(a["sound"], 3, "a D-box and a rib")
    for key, place in (("made", 0.30), ("moved", 0.40)):
        check_clean(a[f"{key} info"], f"a D-box ({key})")
        # A rib lies in its seat with 2 mm all round the nose, some 300 mm2,
        # and the seat and the sheet are each within a micrometer of the
        # surface under the skin.
        found = overlaps(a[f"{key} overlaps"], 0.6)
        check(found == {}, f"a D-box ({key}): overlaps {found}")
        check_near(a[f"{key} contact"]["distance"], 0.0, 0.003, f"a rib under the D-box ({key})")
        box = boxes(a[f"{key} volumes"])[bodies[0]]
        check_near(box["max"][0], (place - 0.25) * 300.0, 0.3, f"the D-box's end ({key})")
    check(volumes(a["moved volumes"])[bodies[0]] > 1.2 * volume[bodies[0]], "a D-box does not grow with its spar's place")
    check([m["name"] for m in a["made info"]["skins"][0]["members"]] == ["D-Box Inner", "D-Box Outer"],
          f"the D-box's bodies: {a['made info']['skins']}")


def shell(cli, work):
    body = part(SKIN, 1, 1)
    s = started()
    s.undo()
    s.add({"type": "wing_structure", "source": "F1", "ribs": [], "spars": [],
           "skins": [{"id": "k1", "form": "shell", "thickness": "Wall = 1.2 mm", "material": "pla"}]})
    s.good("F2")
    s.query("volumes", "bodies", volumes=True, bbox=True)
    s.query("info", "wing_structure_info", uid="F2")
    ask_inside(s, "shell", [body])
    s.sound("sound", [body])
    set_value(s, "Wall", "2.4 mm")
    s.query("thicker", "bodies", volumes=True, bbox=True)
    a = s.run(cli, work, "shell")
    shape, volume = wing(), volumes(a["volumes"])
    check(set(volume) == {"F1.b0", body}, f"a shell over two panels is {sorted(volume)}")
    check_clean(a["info"], "a shell")
    check_inside(work, "shell", [body], shape)
    check_sound(a["sound"], 1, "a hollow shell")
    walls = sum(surface(shape, panel, side) for panel in (0, 1) for side in (0, 1)) + shape.area(0.0) + shape.area(700.0)
    check_near(volume[body], 1.2 * walls, 0.03 * 1.2 * walls, "the shell's material")
    ratio = volumes(a["thicker"])[body] / volume[body]
    check(1.85 < ratio < 2.0, f"twice the thickness is {ratio:.3f} times the material")
    for key in ("volumes", "thicker"):
        box = boxes(a[key])
        for end in ("min", "max"):
            for own, whole in zip(box[body][end], box["F1.b0"][end]):
                check_near(own, whole, 0.01, f"the shell's {end} corner ({key})")


def refusals(cli, work):
    s = started()
    definition = again(structure_definition())
    s.query("before", "bodies", volumes=True)
    refused(s, {**definition, "skins": [{"id": "k1", "thickness": 20}]}, "the skin leaves no room inside the wing")
    refused(s, {**definition, "skins": [{"id": "k1", "form": "shell", "end": {"ratio": 0.5}, "thickness": 1}]},
            "a closed shell goes all round the wing")
    refused(s, {**definition, "skins": [{"id": "k1", "end": {"spar": "s9"}, "thickness": 1}]},
            "a spar that the structure does not have")
    s.query("after", "bodies", volumes=True)
    twice = [{"id": f"k{n}", "sides": "upper", "thickness": 1} for n in (1, 2)]
    s.query("twice", "wing_structure_info", uid="F2", **{"def": {**definition, "skins": twice}})
    a = s.run(cli, work, "refusals")
    check(volumes(a["before"]) == volumes(a["after"]), "a refused skin changes a body")
    check(any(f["kind"] == "skin_fit" and "Two skins" in f["message"] for f in a["twice"]["findings"]),
          f"two skins in one place: {a['twice'].get('findings') or a['twice']}")


CASES = (sheets, dbox, shell, refusals)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", help="only this one (more than once: these)")
    run_cases(CASES, parser.parse_args())


if __name__ == "__main__":
    main()
