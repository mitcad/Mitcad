# SPDX-License-Identifier: MIT
"""Openings that make the ribs of a Wing Structure lighter (mitcad#7785) with
the real kernel, on the design of wing_parts.py.

- `shapes`: round, elliptical, rounded rectangular, outline-following and
  sketched ones. In every rib each keeps the widths asked for to the rib's
  outline and to every other opening, none is larger than the greatest size,
  and the rib is one valid solid with the volume of what is left.
- `spar_moves`: the main spar moved into an opening: the openings make room,
  with the same widths, and the ribs stay whole.
- `choices`: ribs left out, a rib with widths of its own and a part of the
  chord that stays whole; widths that leave no room skip the opening and say
  so, and no width is made smaller.

  python3 wing-lightening-test.py --cli <mitcad-cli> --work <folder> [--case NAME]
"""

import argparse
import math

from reported_designs import check
from wing_parts import (RIBS, apart, area_of, check_clean, kinds, rib, set_value, started, structure_definition, volumes,
                        wing)
from wing_shapes import again, check_near, check_sound, run_cases

EDGE_WIDTH, WEB_WIDTH, WIDEST, TALLEST = 5.0, 6.0, 45.0, 16.0
# The lines of the answers are drawn: a curve's points lie on it, the lines
# between them inside it.
DRAWN = 0.05
SHAPES = {"round": {"type": "round"}, "ellipse": {"type": "ellipse"},
          "rounded_rectangle": {"type": "rounded_rectangle", "corner_radius": 2},
          "outline": {"type": "outline", "corner_radius": 2},
          "sketch": {"type": "sketch", "profile": {"sketch": "F2",
                                                   "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}}}


def openings(shape, **fields):
    return [{"id": "l1", "shape": shape, "chord_start_ratio": "5 %", "chord_end_ratio": "90 %",
             "edge_width": "EdgeWidth = 5 mm", "web_width": "WebWidth = 6 mm",
             "maximum_width": WIDEST, "maximum_height": TALLEST, **fields}]


def check_widths(info, what, edges=None):
    """The widths of every rib of an answer; how many openings each has.
    `edges`: another edge width by a rib's key."""
    count = {}
    for one in info["ribs"]:
        key, outline = one["key"].split(":")[1], one["outline"]
        holes = one.get("lightening", [])
        count[key] = len(holes)
        edge = (edges or {}).get(key, EDGE_WIDTH)
        others = [o["outline"] for o in one["openings"]]
        for i, hole in enumerate(holes):
            line = hole["outline"]
            check(hole["width"] <= WIDEST + 1e-6 and hole["height"] <= TALLEST + 1e-6,
                  f"{what}: an opening of {hole['width']} by {hole['height']} mm in {key}")
            check(min(hole["width"], hole["height"]) >= 3.0, f"{what}: a tiny opening in {key}")
            check(apart(line, outline) >= edge - DRAWN,
                  f"{what}: {apart(line, outline):.3f} mm to the outline of {key}, asked for {edge}")
            for other in others + [h["outline"] for h in holes[:i]]:
                check(apart(line, other) >= WEB_WIDTH - DRAWN,
                      f"{what}: {apart(line, other):.3f} mm between two openings of {key}")
    return count


def check_volumes(info, volume, what, ellipses=False):
    """Each rib is 2 mm of what its lines leave. An ellipse goes by its axes:
    its line is drawn with too few points for its area."""
    shape = wing()
    for one in info["ribs"]:
        holes = [0.25 * math.pi * h["width"] * h["height"] if ellipses else area_of(h["outline"])
                 for h in one.get("lightening", [])]
        left = 2.0 * (shape.area(one["plane"]["origin"][2]) - sum(holes)
                      - sum(area_of(o["outline"]) for o in one["openings"]))
        check_near(volume[one["uid"]], left, 3e-3 * left, f"{what}: the volume of {one['key']}")


def shapes(cli, work):
    s = started()
    s.undo()
    # The sketched opening: 14 by 8 mm.
    s.cmd("sketch.create", plane="xy")
    s.cmd("sketch.add_rectangle", sketch="F2", corner=[0, 0], width=14, height=8)
    names = [rib(key).replace("F2.", "F3.") for key in ("root", "p1", "tip")]
    for key, shape in SHAPES.items():
        s.add(structure_definition(lightening=openings(shape)))
        s.query(key, "wing_structure_info", uid="F3")
        s.query(f"{key} volumes", "bodies", volumes=True)
        s.sound(f"{key} sound", names)
        s.undo()
    a = s.run(cli, work, "shapes")
    for key in SHAPES:
        info = a[key]
        check(not info.get("error"), f"{key}: {info.get('error')}")
        count = check_widths(info, key)
        check(all(count[one] >= 2 for one in ("root", "p1.1", "p1.2")), f"{key}: the openings {count}")
        check(info["counts"].get("lightening") == sum(count.values()), f"{key}: the counts {info['counts']}, {count}")
        check_volumes(info, volumes(a[f"{key} volumes"]), key, key == "ellipse")
        check_sound(a[f"{key} sound"], len(names), f"ribs with openings ({key})")
    sizes = {(round(h["width"], 6), round(h["height"], 6))
             for one in a["sketch"]["ribs"] for h in one.get("lightening", [])}
    check(sizes == {(14.0, 8.0)}, f"the sketched openings are {sizes}")


def spar_moves(cli, work):
    s = started(lightening=openings(SHAPES["outline"]))
    s.query("before", "wing_structure_info", uid="F2")
    set_value(s, "SparPlace", "0.42")
    s.query("after", "wing_structure_info", uid="F2")
    s.query("volumes", "bodies", volumes=True)
    s.sound("sound", [rib(key) for key in RIBS])
    s.undo()
    s.query("undone", "wing_structure_info", uid="F2")
    a = s.run(cli, work, "spar-moves")
    middle = next(o for o in a["after"]["ribs"][1]["openings"] if o["spar"] == "s1")["outline"]
    x = sum(p[0] for p in middle) / len(middle)
    hit = [h for h in a["before"]["ribs"][1]["lightening"]
           if min(p[0] for p in h["outline"]) < x < max(p[0] for p in h["outline"])]
    check(hit, "the spar's new place was in no opening: the case shows nothing")
    for key in ("before", "after"):
        check_widths(a[key], f"the spar {key} its move")
        check(not kinds(a[key], "disconnected"), f"a rib in pieces {key} the move")
    check_volumes(a["after"], volumes(a["volumes"]), "the spar moved")
    check_sound(a["sound"], len(RIBS), "ribs after the spar's move")
    check(a["undone"]["ribs"] == a["before"]["ribs"], "undone, the openings are others")


def choices(cli, work):
    s = started()
    made = again(structure_definition())
    own = {**made, "lightening": openings(SHAPES["round"], exclude=["r1:p1.2"],
                                          kept=[{"id": "x1", "start_ratio": 0.45, "end_ratio": 0.60}]),
           "overrides": [*made["overrides"],
                         {"rib": "r1:p1.3", "lightening": [{"lightening": "l1", "edge_width": 8}]}]}
    s.edit("F2", own)
    s.query("own", "wing_structure_info", uid="F2")
    set_value(s, "EdgeWidth", "9.5 mm")
    s.query("narrow", "wing_structure_info", uid="F2")
    s.query("status", "timeline")
    s.sound("sound", [rib(key) for key in RIBS])
    a = s.run(cli, work, "choices")
    count = check_widths(a["own"], "own values", {"p1.3": 8.0})
    check(count["p1.2"] == 0 and count["p1.1"] and count["p1.3"], f"with a rib left out: {count}")
    check_clean({"findings": [f for f in a["own"]["findings"] if f["kind"] != "opening_skipped"]}, "own values")
    for one in a["own"]["ribs"]:
        xs = [p[0] for p in one["outline"]]
        kept = [min(xs) + share * (max(xs) - min(xs)) for share in (0.45, 0.60)]
        for hole in one.get("lightening", []):
            at = [p[0] for p in hole["outline"]]
            check(max(at) <= kept[0] + 0.01 or min(at) >= kept[1] - 0.01, f"an opening in the kept part of {one['key']}")
    # At the tip the wing is 21.6 mm high: 2.6 mm are left between the edges.
    skipped = kinds(a["narrow"], "opening_skipped")
    check(any(f.get("rib") == "r1:tip" and f["places"] for f in skipped), f"no room at the tip: {skipped}")
    count = check_widths(a["narrow"], "wide edges", {**{key: 9.5 for key in RIBS}, "p1.3": 8.0})
    check(count["tip"] == 0 and count["root"] > 0, f"wide edges: {count}")
    status = next(f["status"] for f in a["status"]["features"] if f["uid"] == "F2")
    check(status == "warning", f"skipped openings leave the feature {status}")
    check_sound(a["sound"], len(RIBS), "ribs with wide edges")


CASES = (shapes, spar_moves, choices)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", help="only this one (more than once: these)")
    run_cases(CASES, parser.parse_args())


if __name__ == "__main__":
    main()
