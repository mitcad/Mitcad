# SPDX-License-Identifier: MIT
"""Continuous lines of a sheet's 2D drafting are solid in the PDF, on the
reporter's plate (mitcad#7743, MitCad Cloud report #2678; never committed).

The design is in `cloud-2678/` under MITCAD_MITCAD_REPORTED, found by its
content id or its archive's (reported_designs.py): a 120 x 80 mm plate on
Drawing1's Model tab, its rounded outline and five holes on the layer
Outline and seven dimensions on Dimensions, both Continuous, and two center
lines on Center, seen at 1:1 on Sheet1 and at 1:2 on Sheet2. The title block
ends in the projection symbol's chain lines, whose dashes the PDF kept for
the whole plot: everything was drawn dash-dotted.

As reported (Line Type ByLayer) and with the outline, the holes and the
dimensions set to Continuous, all sheets in one file and each sheet in its
own, each page's content is read and

- every line of the model space is stroked with no dash pattern in effect;
- the outline's lines and arcs meet end to end all round it, and each hole
  is one closed circle;
- the 120 mm dimension's extension lines and dimension line run without a
  gap;
- the center line is drawn in pieces with gaps, its own pattern;
- the title block keeps its chain lines.

Skipped when the folder or the design is not there.

  python3 drafting-pdf-solid-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import re

from reported_designs import check, find_design, run

FOLDER = "cloud-2678"
IDS = ("d5a6c364", "554226aa")  # the report's archive, the design in it
SKIP = "drafting pdf solid reported: skipped"
DRAWING = "D1"
# Each sheet's scale, its view's place and the middle of its window.
SHEETS = ((1.0, (121.85604, 167.12511), (57.98805, 31.66518)),
          (0.5, (141.68694, 157.87327), (50.28180, 34.96246)))
HOLES = ((15, 15, 5), (15, 65, 5), (105, 15, 5), (105, 65, 5), (60, 40, 15))
# The outline, the holes and the dimensions.
CONTINUOUS = ["B", "C", "D", "E", "F", "10", "13", "14", "15", "16", "17", "18", "19"]
BLACK, RED, BLUE = (0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 0.0, 1.0)
OUTLINE = 2 * (100 + 60) + 20 * math.pi  # its length round, mm
DIMENSION_Y = -21.85726  # the 120 mm dimension's line
SOLID = "[] 0"
CHAIN = "[12 1.5 0.5 1.5] 0"
NEAR = 0.05  # sheet mm


def page_content(data, page):
    """The content of page `page`: the object after the page's, from 6 on."""
    found = re.search(rb"(?:^|\n)%d 0 obj\b.*?stream\r?\n(.*?)\nendstream" % (6 + 2 * page), data, re.S)
    check(found is not None, f"the PDF has no content of page {page + 1}")
    text = found.group(1).decode("latin-1")
    return re.sub(r"\((?:\\.|[^\\()])*\)|<[0-9A-Fa-f]*>", " ", text)


def strokes(content):
    """Each stroked path: the dash pattern in effect, the ink, whether it is
    in a clip (a view of the model space) and its points."""
    found, saved, operands, path = [], [], [], []
    dash, ink, clipped = SOLID, BLACK, False
    for word in content.split():
        if not word[0].isalpha():
            operands.append(word)
            continue
        if word == "q":
            saved.append((dash, ink, clipped))
        elif word == "Q":
            dash, ink, clipped = saved.pop()
        elif word == "d":
            dash = " ".join(operands)
        elif word == "RG":
            ink = tuple(float(v) for v in operands)
        elif word == "G":
            ink = (float(operands[0]),) * 3
        elif word.startswith("W"):
            clipped = True
        elif word in ("m", "l", "c"):
            point = (float(operands[-2]), float(operands[-1]))
            path = [point] if word == "m" else path + [point]
        elif word in ("S", "s"):
            found.append((dash, ink, clipped, path + path[:1] if word == "s" else path))
            path = []
        operands = []
    return found


def length(path):
    return sum(math.dist(a, b) for a, b in zip(path, path[1:]))


def spans(paths, axis, value):
    """The parts of the line `axis` = `value` that `paths` cover, in order
    along it, those that meet as one."""
    along = sorted((min(q[1 - axis] for q in p), max(q[1 - axis] for q in p)) for p in paths
                   if all(abs(q[axis] - value) <= NEAR for q in p))
    joined = []
    for low, high in along:
        if joined and low - joined[-1][1] <= NEAR:
            joined[-1][1] = max(joined[-1][1], high)
        else:
            joined.append([low, high])
    return joined


def check_page(what, content, sheet):
    scale, place, middle = SHEETS[sheet]

    def at(x, y):
        return (place[0] + (x - middle[0]) * scale, place[1] + (y - middle[1]) * scale)

    drawn = strokes(content)
    own = [dash for dash, _, clipped, _ in drawn if not clipped]
    check(CHAIN in own, f"{what}: the title block has no chain line: {sorted(set(own))}")
    plotted = [(ink, path) for _, ink, clipped, path in drawn if clipped]
    patterns = {dash for dash, _, clipped, _ in drawn if clipped}
    check(patterns == {SOLID}, f"{what}: the model space is stroked with the patterns {sorted(patterns)}")

    black = [path for ink, path in plotted if ink == BLACK]
    holes = [p for p in black if math.dist(p[0], p[-1]) <= NEAR]
    for x, y, radius in HOLES:
        circles = [p for p in holes if all(abs(math.dist(q, at(x, y)) - radius * scale) <= NEAR for q in p)]
        check(len(circles) == 1, f"{what}: the hole at {x},{y} is drawn as {len(circles)} closed circles, not 1")
    outline = [p for p in black if math.dist(p[0], p[-1]) > NEAR]
    ends = [(i, q) for i, p in enumerate(outline) for q in (p[0], p[-1])]
    loose = [q for i, q in ends if not any(j != i and math.dist(q, other) <= NEAR for j, other in ends)]
    check(not loose, f"{what}: the outline has open ends at {loose}")
    round_it = sum(length(p) for p in outline)
    check(abs(round_it - OUTLINE * scale) <= 0.2, f"{what}: the outline is {round_it:.3f} mm long, "
                                                  f"not {OUTLINE * scale:.3f}")

    blue = [path for ink, path in plotted if ink == BLUE]
    for name, axis, value, size in (("extension line at 0", 0, at(0, 0)[0], 40 - DIMENSION_Y),
                                    ("extension line at 120", 0, at(120, 0)[0], 40 - DIMENSION_Y),
                                    ("line", 1, at(0, DIMENSION_Y)[1], 120)):
        found = spans(blue, axis, value)
        check(any(high - low >= 0.9 * size * scale for low, high in found),
              f"{what}: the 120 mm dimension's {name} is not whole: {found}")

    pieces = spans([path for ink, path in plotted if ink == RED], 1, at(0, 40)[1])
    gaps = [b[0] - a[1] for a, b in zip(pieces, pieces[1:])]
    check(gaps and min(gaps) > 1.0, f"{what}: the center line has no gaps of its own: {pieces}")
    print(f"ok   {what}: the outline, the holes and the 120 mm dimension solid, the center line in {len(pieces)} pieces")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    design = find_design(work, FOLDER, SKIP, ids=IDS)
    if design is None:
        return
    files, steps = [], []
    for setting in ("by-layer", "continuous"):
        if setting == "continuous":
            steps.append({"cmd": "drafting_set_properties", "drawing": DRAWING, "handles": CONTINUOUS,
                          "linetype": "Continuous"})
        for name, sheets in (("all", (0, 1)), ("sheet1", (0,)), ("sheet2", (1,))):
            path = os.path.join(work, f"{setting}-{name}.pdf")
            step = {"cmd": "export_drawing", "path": path, "drawing": DRAWING}
            if len(sheets) == 1:
                step["sheet"] = sheets[0]
            steps.append(step)
            files.append((f"{setting}, {name}", path, sheets))
    run(args.cli, work, "exports", design, steps)
    for what, path, sheets in files:
        with open(path, "rb") as f:
            data = f.read()
        pages = len(re.findall(rb"/Type */Page(?![a-zA-Z])", data))
        check(pages == len(sheets), f"{what}: {pages} pages, not {len(sheets)}")
        for page, sheet in enumerate(sheets):
            check_page(f"{what}, page {page + 1}", page_content(data, page), sheet)


if __name__ == "__main__":
    main()
