# SPDX-License-Identifier: MIT
"""Detachable joints of a Wing Structure (mitcad#7785) with the real kernel,
on the design of wing_parts.py with both halves.

- `joints`: a straight tube through both halves at the root and an angled rod
  with a pin where the dihedral changes. The joiners have the sizes asked for,
  their sockets clear them by the clearance and lie on one line along the way
  the outer side comes off, every other body lies on one side of each joint,
  and nothing overlaps. The outer panel moved off along that way touches
  nothing on it.
- `sleeves`: sleeves round the rod, and a hollow shell in two parts with the
  joint's socket through its end walls.
- `faults`: a joiner in the way of a spar, one that is not deep enough and one
  at the last panel's end are told or refused.

  python3 wing-joiners-test.py --cli <mitcad-cli> --work <folder> [--case NAME]
"""

import argparse
import math

from reported_designs import check
from wing_parts import (JOINT, RIBS, SKIN, WHOLE, bodies_of, boxes, check_clean, kinds, overlaps, part, refused, rib,
                        structure_definition, volumes, wing_definition)
from wing_shapes import Steps, again, check_near, check_sound, run_cases

ROOT = {"id": "j1", "name": "Root Tube", "at": "root", "section": {"type": "tube", "diameter": 12, "wall": 1},
        "chord_ratio": "45 %", "inner_depth": "RootDepth = 120 mm", "outer_depth": "RootDepth", "clearance": 0.15,
        "material": "carbon_fiber"}
ANGLED = {"id": "j2", "name": "Panel Joiner", "at": "p1", "form": "angled", "section": {"type": "rod", "diameter": 8},
          "chord_ratio": "45 %", "inner_depth": 110, "outer_depth": 110, "clearance": "PanelFit = 0.1 mm",
          "pins": [{"id": "x1", "chord_ratio": "80 %", "diameter": 3, "depth": 10, "clearance": 0.1}],
          "material": "steel", "pin_material": "steel"}
STOCK = {"edges": [{"id": "e1", "side": "leading", "section": {"type": "fitted", "width": 12},
                    "start": WHOLE[0], "end": WHOLE[1], "material": "wood_balsa"}],
         "skins": [{"id": "k1", "sides": "upper", "start": {"ratio": 0.4}, "end": {"ratio": 0.6}, "thickness": 1,
                    "panels": ["p1", "p2"], "material": "wood_balsa"}]}
TUBE, ROD, PIN = part(JOINT, 1, 0), part(JOINT, 2, 0), part(JOINT, 2, 0, 3)


def both(**fields):
    s = Steps()
    s.add(wing_definition(symmetry="both"))
    s.add(structure_definition(**fields))
    s.good("F2")
    return s


def middle_of(line):
    xs, ys = [p[0] for p in line], [p[1] for p in line]
    return (0.5 * (min(xs) + max(xs)), 0.5 * (min(ys) + max(ys)), sum(p[2] for p in line) / len(line))


def joints(cli, work):
    s = both(joints=[ROOT, ANGLED], **STOCK)
    s.query("info", "wing_structure_info", uid="F2")
    s.query("bodies", "bodies", volumes=True, bbox=True)
    first = s.run(cli, work, "joints", save="joints.mitcad")
    info = first["info"]
    check_clean(info, "two joints")
    known = bodies_of(info)
    volume = volumes(first["bodies"])
    check(set(volume) - {"F1.b0", "F1.b1"} == set(known), f"bodies nobody tells of: {set(volume) ^ set(known)}")
    # The tube is one for both halves, the panels' joiners are two.
    mirrored = part(JOINT, 2, 0, 0, True)
    joiners = {u for u, kind in known.items() if kind == "joints"}
    check(joiners == {TUBE, ROD, PIN, mirrored, part(JOINT, 2, 0, 3, True)}, f"the joints' bodies are {joiners}")
    check_near(volume[TUBE], math.pi * (36 - 25) * 240, 1.0, "the root's tube")
    for rod in (ROD, mirrored):
        check_near(volume[rod], math.pi * 16 * 220, 2.0, "a panel's rod")
    check_near(volume[PIN], math.pi * 2.25 * 20, 0.2, "a pin")

    # Each other body is on one side of every joint, and both ribs of a
    # station are there.
    box = boxes(first["bodies"])
    for uid, kind in known.items():
        if kind == "joints":
            continue
        low, high = box[uid]["min"][2], box[uid]["max"][2]
        for z in (-400.0, 0.0, 400.0):
            check(high <= z + 1e-3 or low >= z - 1e-3, f"{uid} ({kind}) goes through the joint at {z}")
    ends = [rib["uid"] for rib in info["ribs"] if rib["key"].split(":")[1].rstrip("+") in ("root", "p1")]
    check(len(ends) == 6, f"the ribs at the joints: {ends}")

    # The sockets lie on one line: at the root along the span, in the outer
    # panel along the way it comes off.
    told = {one["id"]: one for one in info["joints"]}
    off = told["j2"]["comes_off"][0]
    check(off[2] > 0.9 and off[1] > 0.0, f"the outer panel comes off along {off}")

    def sockets(joint, choose):
        return [middle_of(o["outline"]) for rib in info["ribs"] if choose(rib)
                for o in rib["openings"] if o.get("joint") == joint and middle_of(o["outline"])[0] < 90]
    # Two ribs in each half are within its 120 mm; the pin is farther aft.
    holes = sockets("j1", lambda rib: True)
    check(len(holes) == 4, f"the root's tube goes through {len(holes)} ribs")
    for hole in holes:
        check(math.dist(hole[:2], holes[0][:2]) < 1e-3, f"the sockets of the root's tube at {holes}")
    outer = sorted(sockets("j2", lambda rib: not rib["mirrored"] and rib["plane"]["origin"][2] > 400.0),
                   key=lambda p: p[2])
    check(len(outer) == 2, f"the rod's sockets in the outer panel: {outer}")
    for hole in outer[1:]:
        way = [(b - a) / (hole[2] - outer[0][2]) for a, b in zip(outer[0], hole)]
        wanted = [v / off[2] for v in off]
        check(math.dist(way, wanted) < 2e-3, f"the sockets go along {way}, the panel comes off along {wanted}")

    s = Steps()
    moving = [rib["uid"] for rib in info["ribs"] if not rib["mirrored"] and rib["plane"]["origin"][2] > 400.0]
    still = [rib["uid"] for rib in info["ribs"] if not rib["mirrored"] and rib["plane"]["origin"][2] < 400.0]
    s.query("overlaps", "interference", bodies=list(known))
    for joiner, ribs, name in ((TUBE, [u for u in ends if box[u]["min"][2] < 100 and box[u]["max"][2] > -100], "root"),
                               (ROD, [u for u in ends if box[u]["min"][2] > 390], "panel")):
        for uid in ribs:
            s.query(f"{name} {uid}", "minimum_distance", first=[{"body": joiner}], second=[{"body": uid}])
    s.sound("sound", [TUBE, ROD, *ends])
    # Off by a part of the way, and all of it.
    for far in (15.0, 60.0, 140.0):
        s.add({"type": "move", "bodies": moving, "transform": {
            "type": "translate_xyz", **{axis: round(far * v, 6) for axis, v in zip("xyz", off)}}})
        s.query(f"off {far}", "interference", bodies=[ROD, PIN, *moving, *still])
        s.undo()
    a = s.run(cli, work, "joined", design="joints.mitcad")
    check(overlaps(a["overlaps"]) == {}, f"overlaps: {overlaps(a['overlaps'])}")
    for key, answer in a.items():
        if key.startswith(("root ", "panel ")):
            check_near(answer["distance"], 0.15 if key.startswith("root") else 0.1, 0.01, f"the socket's clearance, {key}")
        if key.startswith("off "):
            check(overlaps(answer) == {}, f"the outer panel {key} mm: {overlaps(answer)}")
    check_sound(a["sound"], 8, "joiners and the ribs at the joints")


def sleeves(cli, work):
    joint = {**again(ANGLED), "clearance": 0.1, "sleeve_wall": 0.6, "sleeve_material": "carbon_fiber"}
    joint.pop("pins")
    s = Steps()
    s.add(wing_definition())
    s.add(structure_definition(joints=[joint]))
    s.good("F2")
    tubes = [part(JOINT, 2, 0, 1), part(JOINT, 2, 0, 2)]
    s.query("info", "wing_structure_info", uid="F2")
    s.query("volumes", "bodies", volumes=True)
    s.query("overlaps", "interference", bodies=[ROD, *tubes, *map(rib, RIBS), "F2.b1001400",
                                                "F2.b1001", "F2.b1002", "F2.b2001", "F2.b2002"])
    for tube in tubes:
        s.query(f"fit {tube}", "minimum_distance", first=[{"body": ROD}], second=[{"body": tube}])
    s.undo()
    shells = [part(SKIN, 1, 1), part(SKIN, 1, 2)]
    s.add({"type": "wing_structure", "source": "F1", "ribs": [], "spars": [], 
           "joints": [{k: v for k, v in joint.items() if not k.startswith("sleeve")}],
           "skins": [{"id": "k1", "form": "shell", "thickness": 1.2, "material": "pla"}]})
    s.good("F2")
    s.query("shell overlaps", "interference", bodies=[ROD, *shells])
    s.query("shells", "bodies", volumes=True)
    s.sound("sound", [ROD, *shells])
    a = s.run(cli, work, "sleeves")
    check_clean(a["info"], "sleeves")
    volume = volumes(a["volumes"])
    for tube in tubes:
        check_near(volume[tube], math.pi * (4.7 ** 2 - 4.1 ** 2) * 110, 3.0, "a sleeve")
    # Each sleeve ends in the station's plane, and the rod bends halfway
    # between its two directions: in one sleeve's mouth it is still on the
    # other one's line, and as much nearer to the wall.
    ways = [[b - c for b, c in zip(m["axis"][-1], m["axis"][0])] for m in a["info"]["joints"][0]["members"][1:]]
    lean = [math.acos(abs(way[2]) / math.hypot(*way)) for way in ways]
    mouth = (4.1 / math.cos(min(lean)) - 4.0 / math.cos(max(lean))) * math.cos(max(lean))
    check(0.03 < mouth < 0.1, f"the sleeves lean by {lean}")
    nearest = min(a[f"fit {tube}"]["distance"] for tube in tubes)
    check_near(nearest, mouth, 0.01, "the rod in the mouth of its sleeve")
    check(all(a[f"fit {tube}"]["distance"] < 0.105 for tube in tubes), "the rod is loose in its sleeve")
    check(overlaps(a["overlaps"]) == {}, f"sleeves: overlaps {overlaps(a['overlaps'])}")
    check(set(volumes(a["shells"])) == {"F1.b0", ROD, *shells}, f"the shells: {sorted(volumes(a['shells']))}")
    check(overlaps(a["shell overlaps"]) == {}, f"a rod in the shells: {overlaps(a['shell overlaps'])}")
    check_sound(a["sound"], 3, "two shells and their joiner")


def faults(cli, work):
    s = Steps()
    s.add(wing_definition())
    s.add(structure_definition())
    definition = again(structure_definition())
    joint = {**ANGLED, "clearance": 0.1}
    # The tube at 30 % has a bore of 8 mm: a rod of 8 would go into it.
    s.query("in the way", "wing_structure_info", uid="F2",
            **{"def": {**definition, "joints": [{**joint, "chord_ratio": "30 %",
                                                 "section": {"type": "rod", "diameter": 9}}]}})
    s.query("shallow", "wing_structure_info", uid="F2",
            **{"def": {**definition, "joints": [{**joint, "outer_depth": 6}]}})
    s.query("before", "bodies", volumes=True)
    refused(s, {**definition, "joints": [{**joint, "at": "p2"}]}, "a joint is at the outer end of the last panel")
    refused(s, {**definition, "joints": [{**joint, "outer_depth": 900}]}, "a joiner goes past the end of the wing")
    s.query("after", "bodies", volumes=True)
    a = s.run(cli, work, "faults")
    found = kinds(a["in the way"], "joiner_fit")
    check(any(f["spars"] == ["s1"] and f["places"] and f["amount"] > 0 for f in found),
          f"a joiner in the main spar: {a['in the way'].get('findings') or a['in the way']}")
    found = kinds(a["shallow"], "joiner_fit")
    check(any("deep enough" in f["message"] and abs(f["amount"] - 6.0) < 1e-6 for f in found),
          f"6 of 12 mm deep: {a['shallow'].get('findings') or a['shallow']}")
    check(volumes(a["before"]) == volumes(a["after"]), "a refused joint changes a body")


CASES = (joints, sleeves, faults)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", help="only this one (more than once: these)")
    run_cases(CASES, parser.parse_args())


if __name__ == "__main__":
    main()
