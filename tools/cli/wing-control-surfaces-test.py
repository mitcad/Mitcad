# SPDX-License-Identifier: MIT
"""Ailerons and flaps of a Wing Structure (mitcad#7785) with the real kernel,
on the design of wing_parts.py with both halves.

- `surfaces`: a flap in the inner panels and an aileron in the outer ones,
  each with two hinges, over trailing stock and a skin. The surfaces are the
  wing's own outer shape, the ribs, the stock and the skin end in front of
  them, and nothing overlaps. Turned about their hinge lines by what `motion`
  tells, over the whole travel and on both sides, the surfaces with their
  leaves touch nothing; an aileron's sides go against each other, a flap's
  together. Another chord of the hinge line, another neutral angle.
- `collisions`: a nose with too little bevel runs into the ribs on its way:
  told, and there in the solids; so is a spar behind the hinge line, and a
  surface over the bend between two panels is refused.

  python3 wing-control-surfaces-test.py --cli <mitcad-cli> --work <folder> [--case NAME]
"""

import argparse
import math

from reported_designs import check
from wing_parts import (CONTROL, RIBS, SPARS, WHOLE, ask_inside, bodies_of, boxes, check_clean, check_inside, kinds,
                        overlaps, part, refused, rib, set_value, structure_definition, volumes, wing, wing_definition)
from wing_shapes import Steps, again, check_near, check_sound, run_cases

HINGES = {"count": 2, "width": 12, "leaf": 8, "thickness": 0.6, "pin_diameter": 1, "clearance": 0.15}


def surface(number, kind, panel, start, end, **fields):
    # The outer panel's hinge line leans by its dihedral of 8 degrees: turned,
    # a surface goes 1.5 mm along the span there while it is still between the
    # wing's two sides.
    return {"id": f"c{number}", "kind": kind, "start": {"panel": panel, "at_ratio": start},
            "end": {"panel": panel, "at_ratio": end}, "hinge_ratio": "75 %", "gap": 1, "end_clearance": 2,
            "up_angle": "20 deg", "down_angle": "20 deg", "hinges": HINGES, "material": "wood_balsa",
            "hinge_material": "steel", **fields}


AILERON = surface(1, "aileron", "p2", "20 %", "90 %", hinge_ratio="HingePlace = 75 %", neutral_angle="Neutral = 0 deg")
FLAP = surface(2, "flap", "p1", "10 %", "60 %", down_angle="30 deg", bevel_angle="35 deg")
STOCK = {"edges": [{"id": "e1", "side": "trailing", "section": {"type": "triangular", "width": 25},
                    "start": WHOLE[0], "end": WHOLE[1], "clearance": 0.1, "material": "wood_balsa"}],
         "skins": [{"id": "k1", "sides": "upper", "start": {"ratio": 0.4}, "thickness": 1, "material": "wood_balsa"}]}


def with_leaves(number, panel, mirrored):
    """The surface and its leaves, which turn, and what of its hinges stays."""
    of = [part(CONTROL, number, panel, piece, mirrored) for piece in range(7)]
    return [of[0], of[2], of[5]], [of[1], of[3], of[4], of[6]]


def turned(s, bodies, line, down):
    """The bodies turned about the hinge line with the trailing edge down by
    so many degrees: aft of a line that goes outwards on the first half, up is
    the right-handed turn; on the other half it goes the other way."""
    way = [b - a for a, b in zip(*line)]
    s.add({"type": "move", "bodies": bodies, "transform": {
        "type": "rotate", "axis": {"origin": line[0], "direction": way},
        "angle": f"{-down if way[2] > 0 else down} deg"}})


def lowered(shape, line, z, degrees):
    """The height of the trailing edge's lower corner of the wing's section at
    z, turned about the hinge line with the trailing edge down."""
    chord = shape.chord(z)
    corner = (*shape.placed(z, 0.75 * chord, -0.00126 * chord), z)
    way = [b - a for a, b in zip(*line)]
    way = [w / math.hypot(*way) for w in way]
    arm = [p - a for p, a in zip(corner, line[0])]
    along = sum(a * w for a, w in zip(arm, way))
    turn = math.radians(-degrees)
    return (line[0][1] + arm[1] * math.cos(turn) + (way[2] * arm[0] - way[0] * arm[2]) * math.sin(turn)
            + way[1] * along * (1.0 - math.cos(turn)))


def surfaces(cli, work):
    s = Steps()
    s.add(wing_definition(symmetry="both"))
    s.add(structure_definition(controls=[AILERON, FLAP], **STOCK))
    s.good("F2")
    s.query("info", "wing_structure_info", uid="F2")
    s.query("bodies", "bodies", volumes=True, bbox=True)
    first = s.run(cli, work, "surfaces", save="surfaces.mitcad")
    info, box = first["info"], boxes(first["bodies"])
    check_clean(info, "an aileron and a flap")
    known, volume = bodies_of(info), volumes(first["bodies"])
    check(set(known) == set(volume) - {"F1.b0"}, f"bodies nobody tells of: {set(known) ^ set(volume)}")
    told = {one["id"]: one for one in info["controls"]}
    check([len(told[c]["members"]) for c in ("c1", "c2")] == [14, 14], "a surface has two hinges on each half")

    # A rib in front of the aileron ends the gap before the hinge line; one
    # beside it goes on to the stock.
    check_near(box[rib("p2.1")]["max"][0], 0.5 * 220 - 1, 0.3, "the rib in front of the aileron")
    check(box[rib("tip")]["max"][0] > 0.75 * 180 - 30, "the rib beside the aileron is cut")

    moving, still = {}, set(known)
    for key, number, panel in (("c1", 1, 2), ("c2", 2, 1)):
        for mirrored in (False, True):
            turns, stays = with_leaves(number, panel, mirrored)
            check(set(turns + stays) <= set(known), f"{key}: the bodies of its hinges")
            main = next(m for m in told[key]["members"] if m["uid"] == turns[0])
            moving[key, mirrored] = (turns, main)
            still -= set(turns)
    ratios = {key: main["motion"]["ratio"] for key, (_, main) in moving.items()}
    check(ratios == {("c1", False): 1.0, ("c1", True): -1.0, ("c2", False): 1.0, ("c2", True): 1.0},
          f"how the sides go: {ratios}")

    # What a turned surface can come near: not the main spar, and not the ribs
    # an inch and more beside one.
    away = {number + half for half in (0, 500000)
            for number in (*SPARS["s1"], *(RIBS[key] for key in ("root", "p1.3", "p1", "tip")))}
    beside = [uid for uid in still if int(uid.split(".b")[1]) not in away]
    check(len(beside) == len(still) - 11, f"beside the surfaces: {sorted(beside)}")
    s = Steps()
    s.query("neutral", "interference", bodies=list(known))
    mains = [turns[0] for turns, _ in moving.values()]
    ask_inside(s, "surface", mains)
    s.sound("sound", [*mains, *moving["c1", False][0][1:], part(CONTROL, 1, 2, 1), rib("p2.1"), rib("p1.2")])
    for share in (-1.0, -0.5, 0.5, 1.0):
        everything = []
        for turns, main in moving.values():
            motion = main["motion"]
            given = share * motion["ratio"]
            down = 57.29577951308232 * (given * motion["down_angle"] if given > 0 else given * motion["up_angle"])
            turned(s, turns, main["hinge_line"], round(down, 6))
            everything += turns
        s.query(f"turned {share}", "interference", bodies=[*everything, *beside])
        s.query(f"boxes {share}", "bodies", bbox=True)
        s.undo(len(moving))
    set_value(s, "Neutral", "5 deg")
    s.query("drooped", "bodies", bbox=True)
    s.undo()
    set_value(s, "HingePlace", "0.70")
    s.query("deeper", "bodies", bbox=True, volumes=True)
    s.query("deeper info", "wing_structure_info", uid="F2")
    a = s.run(cli, work, "motion", design="surfaces.mitcad")
    check(overlaps(a["neutral"]) == {}, f"overlaps: {overlaps(a['neutral'])}")
    check_inside(work, "surface", mains, wing())
    check_sound(a["sound"], 9, "the surfaces, leaves and ribs")

    def lowest(key, answer):
        return boxes(answer)[moving[key][0][0]]["min"][1]
    for share in (-1.0, -0.5, 0.5, 1.0):
        found = overlaps(a[f"turned {share}"])
        check(found == {}, f"at {share} of the travel: {found}")
        sides = [lowest(key, a[f"boxes {share}"]) - lowest(key, first["bodies"]) for key in moving]
        # Aileron left and right, flap left and right.
        wanted = [share, -share, share, share]
        check(all((d < -1.0) == (w > 0) for d, w in zip(sides, wanted)),
              f"at {share} of the travel the trailing edges go by {sides}")
    # Its lowest place is where the trailing edge goes at the inner end, 5
    # degrees down; undrooped it is the corner under the hinge line.
    turns, main = moving["c1", False]
    inner = boxes(first["bodies"])[turns[0]]["min"][2]
    wanted = lowered(wing(), main["hinge_line"], inner, 5.0)
    for mirrored in (False, True):
        check_near(lowest(("c1", mirrored), a["drooped"]), wanted, 0.05, "the drooped aileron's trailing edge")
    front = [boxes(answer)[rib("p2.1")]["max"][0] for answer in (first["bodies"], a["deeper"])]
    check_near(front[0] - front[1], 0.05 * 220, 0.1, "the rib in front of a hinge line 5 % farther forward")
    check(volumes(a["deeper"])[mains[0]] > 1.2 * volume[mains[0]], "a hinge line farther forward gives no deeper aileron")
    check_clean(a["deeper info"], "the hinge line moved")


def collisions(cli, work):
    s = Steps()
    s.add(wing_definition())
    s.add(structure_definition())
    definition = again(structure_definition())
    plain = {k: v for k, v in again(AILERON).items() if k not in ("hinges", "hinge_material", "neutral_angle")}
    plain["hinge_ratio"] = "75 %"
    tight = {**plain, "bevel_angle": "2 deg", "gap": 0.4}
    s.edit("F2", {**definition, "controls": [tight]})
    s.query("tight", "wing_structure_info", uid="F2")
    s.query("status", "timeline")
    s.undo()
    s.query("spar", "wing_structure_info", uid="F2",
            **{"def": {**definition, "controls": [{**plain, "hinge_ratio": "60 %"}]}})
    s.query("before", "bodies", volumes=True)
    refused(s, {**definition, "controls": [{**plain, "start": {"panel": "p1", "at_ratio": "50 %"}}]},
            "a control surface goes over a bend of the wing")
    refused(s, {**definition, "controls": [{**plain, "gap": 0}]}, "the hinge gap of a control surface")
    s.query("after", "bodies", volumes=True)
    a = s.run(cli, work, "collisions")
    found = kinds(a["tight"], "control_travel")
    check(any("in front of it" in f["message"] and f["amount"] > 0.5 and f["places"] for f in found),
          f"a nose without a bevel: {a['tight'].get('findings') or a['tight']}")
    check(next(f["status"] for f in a["status"]["features"] if f["uid"] == "F2") == "warning", "a collision is no warning")
    found = kinds(a["spar"], "control_travel")
    check(any(f["spars"] == ["s2"] for f in found),
          f"the rear spar behind the hinge line: {a['spar'].get('findings') or a['spar']}")
    check(volumes(a["before"]) == volumes(a["after"]), "a refused surface changes a body")

    # The same in the solids: clear where it rests, in the rib half way up.
    control = part(CONTROL, 1, 2)
    line = a["tight"]["controls"][0]["members"][0]["hinge_line"]
    s = Steps()
    s.add(wing_definition())
    s.add(structure_definition(controls=[tight]))
    s.query("rest", "interference", bodies=[control, rib("p2.1")])
    turned(s, [control], line, -10)
    s.query("half way", "interference", bodies=[control, rib("p2.1")])
    a = s.run(cli, work, "half-way")
    check(overlaps(a["rest"]) == {}, f"at rest: {overlaps(a['rest'])}")
    check(overlaps(a["half way"]), "half way up the nose is in no rib: the warning is wrong")


CASES = (surfaces, collisions)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", help="only this one (more than once: these)")
    run_cases(CASES, parser.parse_args())


if __name__ == "__main__":
    main()
