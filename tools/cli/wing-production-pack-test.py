# SPDX-License-Identifier: MIT
"""The parts of a wing for the workshop (mitcad#7785) with the real kernel, on
the design of wing_parts.py with both halves, leading stock, a skin, a web and
lightened ribs.

- `listed`: `wing_production` has a row for every body of the structure and
  none for the wing; marks are each part's own, left and right in pairs; the
  masses add up to the design's, the rods' lengths to their axes'; flat parts
  are grouped by material, thickness and grain.
- `written`: a DXF at 1:1 of each flat part, its outline less its openings
  times its thickness being the part's volume, with its mark in it; a STEP
  file of each other one with its volume; the list as CSV. Files are written
  over only when asked, and only the left side's can be written.
- `edited`: another rib spacing gives another list, the files of ribs that are
  gone are told; the nests are made again, and one of a group that is gone goes.

  python3 wing-production-pack-test.py --cli <mitcad-cli> --work <folder> [--case NAME]
"""

import argparse
import csv
import importlib.util
import math
import os

from reported_designs import check
from wing_parts import CHORDS, SPANS, WHOLE, between, set_value, structure_definition, volumes, wing, wing_definition
from wing_shapes import Steps, check_near, moments, run_cases

HERE = os.path.dirname(os.path.abspath(__file__))


def drawn(path, layer):
    """The closed loops of a DXF layer, as wing-manufacturing-test.py reads
    them."""
    where = os.path.join(HERE, "wing-manufacturing-test.py")
    spec = importlib.util.spec_from_file_location("wing_manufacturing", where)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.loops(path, layer)


def design():
    made = structure_definition(
        edges=[{"id": "e1", "side": "leading", "section": {"type": "rectangle", "width": 8, "height": 20},
                "start": WHOLE[0], "end": WHOLE[1], "clearance": 0.1, "machining_allowance": 1,
                "material": "wood_balsa"}],
        skins=[{"id": "k1", "sides": "upper", "start": {"ratio": 0.3}, "end": {"ratio": 0.5}, "thickness": 1,
                "material": "wood_balsa"}],
        lightening=[{"id": "l1", "shape": {"type": "round"}, "chord_end_ratio": 0.6, "edge_width": 5, "web_width": 6}])
    # A web in the inner panel, whose ends are not twisted, low enough for a
    # closed opening in the ribs.
    made["spars"].append({"id": "s3", "name": "Web",
                          "section": {"type": "web", "thickness": 1.5, "lower_margin": 4, "upper_margin": 4},
                          "start": {"panel": "p1", "at_ratio": 0, "chord_ratio": 0.5},
                          "end": {"panel": "p1", "at_ratio": 1, "chord_ratio": 0.5}, "clearance": 0.1,
                          "material": "plywood_birch"})
    s = Steps()
    s.add(wing_definition(symmetry="both"))
    s.add(made)
    s.good("F2")
    return s


def web_leans(thickness=1.5, under=4 + 4 + 1):
    """What the web's outline has over its volume: its front side is the higher
    one, as the wing gets thinner behind it, and at the root its rear side shows
    past the front one, as the web is swept: it lies behind the quarter chord,
    which is straight. `under`: both margins and the skin."""
    middle, sweep = 0.5 * CHORDS[0], 0.25 * (CHORDS[0] - CHORDS[1]) / SPANS[0]
    front, rear = (between(wing(), 0.0, start, start + thickness) / thickness
                   for start in (middle - thickness, middle))
    long = math.hypot(1.0, sweep) * SPANS[0]
    return thickness * (long * (front - rear) / 2 + thickness * sweep * ((front + rear) / 2 - under))


def listed(cli, work):
    s = design()
    s.query("list", "wing_production", uid="F2")
    s.query("info", "wing_structure_info", uid="F2")
    s.query("bodies", "bodies", volumes=True)
    s.query("mass", "properties")
    a = s.run(cli, work, "listed")
    answer, volume = a["list"], volumes(a["bodies"])
    parts = {p["body"]: p for p in answer["parts"]}
    check(set(parts) == set(volume) - {"F1.b0"}, f"the parts are not the structure's bodies: {set(parts) ^ set(volume)}")
    check([one["body"] for one in answer["left_out"]] == ["F1.b0"], f"left out: {answer['left_out']}")
    marks = [p["mark"] for p in answer["parts"]]
    check(len(set(marks)) == len(marks), f"marks that come twice: {sorted(marks)}")
    sides = {side: {p["mark"][:-2] for p in answer["parts"] if p["side"] == side} for side in ("left", "right")}
    check(sides["left"] == sides["right"] and "R1-P1.3" in sides["left"], f"left {sides['left']}, right {sides['right']}")
    check([p["mark"] for p in answer["parts"] if p["side"] == "both"] == ["R1-ROOT"], "the root's rib is on no side")
    check(all(p["quantity"] == 1 for p in answer["parts"]), "a part is counted more than once")
    # Two ribs whose sheets are of one size are still two parts.
    check(parts["F2.b1001002"]["name"] != parts["F2.b1001003"]["name"], "two ribs have one name")

    total = a["mass"]["total"]
    check_near(answer["totals"]["mass"], total["mass"], 1e-9 + 1e-6 * total["mass"], "the parts' mass")
    check_near(answer["totals"]["volume"], total["volume"], 1e-5 * total["volume"], "the parts' volume")
    check(answer["totals"]["without_material"] == [], f"parts without a material: {answer['totals']}")
    for uid, one in parts.items():
        check_near(one["volume"], volume[uid], 1e-6 * volume[uid], f"the volume of {one['mark']}")

    axes = [m["axis"] for m in next(x for x in a["info"]["spars"] if x["id"] == "s1")["members"]]
    long = sum(math.dist(line[0], line[-1]) for line in axes)
    tube = [row for row in answer["stock"] if row["form"] == "tube"]
    check(len(tube) == 1 and tube[0]["size"] == "10 x 1 mm" and len(tube[0]["lengths"]) == 4, f"the tube's stock: {tube}")
    check_near(tube[0]["total_length"], long, 0.05, "the tubes' length")
    blank = [p for p in answer["parts"] if p["kind"] == "edge"]
    check(len(blank) == 4 and all(p["size"] == "10 x 22 mm" for p in blank), f"the leading strips' blanks: {blank}")

    groups = {(g["material"], g["thickness"], g["grain"]): g for g in answer["groups"]}
    check(set(groups) == {("wood_balsa", 2.0, "chord"), ("plywood_birch", 2.0, "chord"), ("plywood_birch", 1.5, "span")},
          f"the groups are {sorted(groups)}")
    check(len(groups["wood_balsa", 2.0, "chord"]["marks"]) == 14, "the balsa ribs of both halves")
    check(groups["plywood_birch", 2.0, "chord"]["marks"] == ["R1-ROOT"], "the plywood rib")
    solid = {p["kind"]: p["reason"] for p in answer["parts"] if p["output"] == "3d"}
    check(set(solid) == {"spar", "edge", "skin"} and all(solid.values()), f"parts without an outline: {solid}")


def written(cli, work):
    for name in ("pack", "left"):
        os.makedirs(os.path.join(work, name), exist_ok=True)
    s = design()
    s.query("list", "wing_production", uid="F2")
    s.told("pack", "export_wing_production", uid="F2", directory="pack", replace=True)
    s.expect(command={"cmd": "export_wing_production", "uid": "F2", "directory": "pack"},
             error_contains="is already in the folder")
    s.expect(command={"cmd": "export_wing_production", "uid": "F2", "directory": "nowhere"},
             error_contains="the folder for the wing's parts is not there")
    left = ["R1-P1.1-L", "S1-P1-L"]
    s.told("left", "export_wing_production", uid="F2", directory="left", marks=left, replace=True)
    a = s.run(cli, work, "written")
    parts = {p["mark"]: p for p in a["list"]["parts"]}
    files = {f["mark"]: f for f in a["pack"]["files"] if f["kind"] != "list"}
    check(set(files) == set(parts), f"files of {set(files) ^ set(parts)}")
    check(a["pack"]["stale"] == [] and a["pack"]["warnings"] == [], f"a new folder: {a['pack']['warnings']}")
    for mark, one in files.items():
        path = os.path.join(work, "pack", one["name"])
        check(os.path.getsize(path) > 0, f"{one['name']} is empty")
        check(one["kind"] == {"dxf": "dxf", "3d": "step"}[parts[mark]["output"]], f"{mark} is written as {one['kind']}")
        if one["kind"] != "dxf":
            continue
        area = sum(abs(moments(loop)[0]) for loop in drawn(path, "CUT_OUTER"))
        area -= sum(abs(moments(loop)[0]) for loop in drawn(path, "CUT_INNER"))
        # Under the skin a rib's edge leans a little, and the web's edges do all
        # along: the outline is the larger side's.
        volume, web = parts[mark]["volume"], mark.startswith("S3")
        check_near(area * parts[mark]["thickness"], volume + (web_leans() if web else 0.0),
                   (1e-3 if web else 5e-3) * volume, f"the outline of {mark}")
        with open(path, encoding="utf-8", errors="replace") as f:
            check(mark in f.read().splitlines(), f"{one['name']} has no label {mark}")
    with open(os.path.join(work, "pack", a["pack"]["files"][-1]["name"]), encoding="utf-8", newline="") as f:
        rows = {row["Mark"]: row for row in csv.DictReader(f)}
    check(set(rows) == set(parts), "the list's marks")
    for mark, row in rows.items():
        check(row["File"] == files[mark]["name"] and row["Material"] == parts[mark]["material_name"],
              f"the list's row of {mark}: {row}")
        check_near(float(row["Mass (g)"]), 1000 * parts[mark]["mass"], 0.001, f"the mass of {mark} in the list")
    check(sorted(f["mark"] for f in a["left"]["files"] if f["kind"] != "list") == left, f"the left side: {a['left']}")

    # A STEP file has its part.
    s = Steps()
    for mark in ("S1-P1-L", "K1-P2-UPPER-R", "E1-P1-L"):
        s.cmd("import_file", path=os.path.join("pack", files[mark]["name"]), structure="base", wrap=False)
        s.query(mark, "bodies", volumes=True)
        s.undo()
    read = s.run(cli, work, "read")
    for mark, answer in read.items():
        found = list(volumes(answer).values())
        check(len(found) == 1, f"{mark}: {len(found)} bodies in its file")
        check_near(found[0], parts[mark]["volume"], 1e-4 * parts[mark]["volume"], f"{mark} in its file")


def edited(cli, work):
    os.makedirs(os.path.join(work, "again"), exist_ok=True)
    nest = {"uid": "F2", "width": 1000, "height": 400, "spacing": 4}
    s = design()
    s.told("first", "export_wing_production", uid="F2", directory="again", replace=True)
    s.told("nests", "nest_wing_production", **nest)
    set_value(s, "RibSpacing", "140 mm")
    s.query("list", "wing_production", uid="F2")
    s.query("bodies", "bodies", volumes=True)
    s.told("second", "export_wing_production", uid="F2", directory="again", replace=True)
    s.told("nested", "nest_wing_production", **nest)
    set_value(s, "RibThickness", "3 mm")
    s.told("thicker", "nest_wing_production", **nest)
    s.query("kept", "cam_nests")
    s.undo()
    s.query("undone", "cam_nests")
    a = s.run(cli, work, "edited")
    marks = {p["mark"] for p in a["list"]["parts"]}
    check({p["body"] for p in a["list"]["parts"]} == set(volumes(a["bodies"])) - {"F1.b0"}, "the list after an edit")
    gone = {"R1-P1.3-L", "R1-P1.3-R"}
    check(not gone & marks and "R1-P1.2-L" in marks, f"400 mm at 140 mm apart: {sorted(marks)}")
    stale = {f["name"] for f in a["first"]["files"] if f.get("mark") in gone}
    check(set(a["second"]["stale"]) == stale and a["second"]["warnings"], f"files of ribs that are gone: {a['second']['stale']}")
    check(all(os.path.isfile(os.path.join(work, "again", name)) for name in stale), "a file of the folder is deleted")

    def by_name(answer):
        return {one["name"]: one for one in answer["nests"]}
    first, second, thicker = by_name(a["nests"]), by_name(a["nested"]), by_name(a["thicker"])
    check(len(first) == 3 and {k: v["nest"] for k, v in first.items()} == {k: v["nest"] for k, v in second.items()},
          f"nested again: {sorted(first)}, {sorted(second)}")
    for nests in (first, second, thicker):
        check(all(one["issues"] == [] for one in nests.values()), f"a part is in no nest: {nests}")
        # Every part lies on its flat side, the web too.
        for name, one in nests.items():
            check(f" {one['thickness']:.3g} mm" in name, f"{name}: parts {one['thickness']} mm thick")
    ribs = next(name for name in first if len(first[name]["marks"]) == 14)
    check(first[ribs]["copies"] == 14 and second[ribs]["copies"] == 12, "the ribs' nest after the edit")
    # The ribs of 3 mm are other sheets; the web's stay.
    check(ribs in a["thicker"]["removed"] and len(a["thicker"]["removed"]) == 2 and len(thicker) == 3,
          f"thicker ribs: {sorted(thicker)}, removed {a['thicker']['removed']}")
    check(sorted(n["name"] for n in a["kept"]["nests"]) == sorted(thicker), "nests of groups that are gone")
    check(sorted(n["name"] for n in a["undone"]["nests"]) == sorted(second), "nesting is not one undo step")


CASES = (listed, written, edited)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", help="only this one (more than once: these)")
    run_cases(CASES, parser.parse_args())


if __name__ == "__main__":
    main()
