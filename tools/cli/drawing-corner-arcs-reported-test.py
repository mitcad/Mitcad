# SPDX-License-Identifier: MIT
"""A flange's rounded corners in a drawing view on the reporter's design
(mitcad#6790, GitHub #1948; never committed).

The reporter's design is in `github-1948/` under MITCAD_MITCAD_REPORTED,
found by its content id or its archive's (reported_designs.py): a 200 x 100
sheet-metal face of 1 mm with a 40 mm flange at each end, one top corner of
each flange rounded to 10 mm by Corner Round, the other to 5 mm by Fillet.
Its Drawing1 has a base view from the front at 1:2 (view 1), a view projected
to the right (view 2), where the flanges are seen square, one behind the
other, and one projected below right (view 3). View 2 drew each rounded
corner as a whole circle.

The sheet is asked for (`drawing`, its `groups`) as it is, with the hidden
lines of every view on, and with those from the triangulation (the
`polygonal` style), and each time:

- no view has a whole circle, nor an arc longer than half a turn, nor a
  closed curve (the design has no hole);
- view 2 has a seen quarter arc of 10 mm and one of 5 mm (from the
  triangulation: arcs that make up a quarter turn at least), their centres
  85 mm apart across the view and 5 mm up it (the flange is 100 mm wide),
  and no arc of those radii longer than a quarter turn.

Skipped when the folder or the design is not there.

  python3 drawing-corner-arcs-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os

from reported_designs import check, find_design, run

FOLDER = "github-1948"
IDS = ("85760748", "897f4085")  # the report's archive, the design in it
SKIP = "drawing corner arcs reported: skipped"
DRAWING = "Drawing1"
VIEWS = (1, 2, 3)
SQUARE = 2  # the view the flanges are seen square in
SCALE = 0.5
RADII = (10.0, 5.0)  # mm: Corner Round's and Fillet's
ACROSS = 100.0 - sum(RADII)  # mm between the corners' centres across the flange
UP = RADII[0] - RADII[1]  # mm between them up it
NEAR = 1e-3  # sheet mm
QUARTER = math.pi / 2.0
SLACK = 1e-4  # radians


def items_of(sheet, ident):
    """The items of the lines of view `ident`."""
    view = next((v for v in sheet["views"] if v.get("id") == ident), None)
    check(view is not None and not view.get("error"), f"view {ident} is not drawn: {view}")
    items = [i for g in sheet["groups"] if g.get("id") == view["group"] for i in g["items"]]
    check(items, f"view {ident} has no lines ({view['group']})")
    return items


def check_sheet(what, sheet, one_arc=True):
    for ident in VIEWS:
        for item in items_of(sheet, ident):
            arc = item.get("arc")
            if arc:
                sweep = abs(arc["end"] - arc["start"])
                check(sweep <= math.pi, f"{what}: view {ident} has an arc of {math.degrees(sweep):.3f} "
                                        f"degrees: {item}")
            line = item.get("polyline")
            if line and len(line) > 3:
                check(not item.get("closed") and math.dist(line[0], line[-1]) > NEAR,
                      f"{what}: view {ident} has a closed curve of {len(line)} points from {line[0]}")
    centres = {}
    swept = {}
    for item in items_of(sheet, SQUARE):
        arc = item.get("arc")
        for radius in RADII:
            if not arc or abs(arc["radius"] - radius * SCALE) > NEAR:
                continue
            sweep = abs(arc["end"] - arc["start"])
            check(sweep <= QUARTER + SLACK, f"{what}: a corner of {radius:g} mm is drawn over "
                                            f"{math.degrees(sweep):.3f} degrees: {item}")
            if item["pen"] != "hidden":
                centres.setdefault(radius, []).append(arc["center"])
                swept.setdefault(radius, []).append(sweep)
    for radius in RADII:
        seen = swept.get(radius, [0.0])
        check((max(seen) if one_arc else sum(seen)) >= QUARTER - SLACK,
              f"{what}: view {SQUARE} has no seen quarter arc of {radius:g} mm: {seen}")
    # One corner at each side of the flange, at its top.
    placed = any(abs(abs(a[0] - b[0]) - ACROSS * SCALE) <= NEAR and abs(abs(a[1] - b[1]) - UP * SCALE) <= NEAR
                 for a in centres[RADII[0]] for b in centres[RADII[1]])
    check(placed, f"{what}: the corner arcs are not at the flange's two top corners: {centres}")
    print(f"ok   {what}: a quarter arc at each corner of view {SQUARE}, no whole circle in views "
          f"{', '.join(str(v) for v in VIEWS)}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    design = find_design(work, FOLDER, SKIP, ids=IDS)
    if design is None:
        return
    asked = {"query": "drawing", "drawing": DRAWING}
    _, answer = run(args.cli, work, "as-reported", design, [], query=asked)
    check_sheet("as reported", answer["sheets"][0])
    for case, style, one_arc in (("hidden-lines", {"hidden_lines": True}, True),
                                 ("polygonal", {"hidden_lines": True, "polygonal": True}, False)):
        steps = [{"cmd": "edit_drawing_view", "drawing": DRAWING, "view": ident, "style": style}
                 for ident in VIEWS]
        _, answer = run(args.cli, work, case, design, steps, query=asked)
        check_sheet(case, answer["sheets"][0], one_arc)
    print("PASS: the rounded corners are quarter arcs on the reported drawing")


if __name__ == "__main__":
    main()
