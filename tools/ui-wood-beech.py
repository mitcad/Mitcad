#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The grain of the three boards of tools/ui-scripts/wood-beech.mitcad-ui
(mitcad#7578) in a picture of the 3D view from above (the TestDriver's
screenshot-view).

Usage: ui-wood-beech.py <log> <picture.png>

In a square of 80 pixels at each board's middle, as the app's log places it
("Body F1.b0 at x,y", "View area x y w h", before the step that took the
picture), the brightness is averaged along the picture's rows and along its
columns, which takes the render's noise away; the spread of the averages
tells the stripes. Lying stripes (F1.b0, whose grain runs along x) spread the
rows' averages, standing ones (F2.b0, along y) the columns', and the board
without a texture (F3.b0) neither. Exits 1 when it is not so.

Only the standard library is used.
"""
import importlib.util
import os
import re
import statistics
import sys

BOARDS = ("F1.b0", "F2.b0", "F3.b0")
HALF = 40


def load_stats():
    here = os.path.dirname(os.path.abspath(__file__))
    spec = importlib.util.spec_from_file_location("stats", os.path.join(here, "ui-image-stats.py"))
    stats = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(stats)
    return stats


def places(log_path, picture):
    """The view area and the boards' middles logged before the picture."""
    shot = re.compile(r"TestDriver: line \d+: screenshot-view .*" + re.escape(os.path.basename(picture)))
    area = re.compile(r"^View area (-?\d+) (-?\d+) (\d+) (\d+)")
    body = re.compile(r"^Body (F\d+\.b0) at (-?\d+),(-?\d+)")
    view, at = None, {}
    with open(log_path, encoding="utf-8", errors="replace") as stream:
        for line in stream:
            if shot.search(line):
                break
            if match := area.match(line):
                view = tuple(int(v) for v in match.groups())
            elif match := body.match(line):
                at[match.group(1)] = (int(match.group(2)), int(match.group(3)))
        else:
            sys.exit("the log has no step that took %s" % os.path.basename(picture))
    if view is None or any(uid not in at for uid in BOARDS):
        sys.exit("the log places neither the view nor every board: %s %s" % (view, at))
    return view, at


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    view, at = places(sys.argv[1], sys.argv[2])
    width, height, bpp, data = load_stats().read_png(sys.argv[2])
    ratio = width / view[2]
    spread = {}
    for uid in BOARDS:
        cx, cy = (round((at[uid][k] - view[k]) * ratio) for k in (0, 1))
        if not (HALF <= cx <= width - HALF and HALF <= cy <= height - HALF):
            sys.exit("%s is not in the picture: %d,%d of %d x %d" % (uid, cx, cy, width, height))
        square = []
        for y in range(cy - HALF, cy + HALF):
            row = data[y]
            square.append([0.2126 * row[x * bpp] + 0.7152 * row[x * bpp + 1] + 0.0722 * row[x * bpp + 2]
                           for x in range(cx - HALF, cx + HALF)])
        spread[uid] = (statistics.pstdev([sum(row) for row in square]) / (2 * HALF),
                       statistics.pstdev([sum(column) for column in zip(*square)]) / (2 * HALF))
    said = ", ".join("%s rows %.2f columns %.2f" % (uid, *spread[uid]) for uid in BOARDS)
    plain = max(spread["F3.b0"])
    along_x, along_y = spread["F1.b0"], spread["F2.b0"]
    wrong = []
    if along_x[0] < 1.5 * along_x[1] or along_x[0] < 1.5 * plain + 0.5:
        wrong.append("no grain along x on F1.b0")
    if along_y[1] < 1.5 * along_y[0] or along_y[1] < 1.5 * plain + 0.5:
        wrong.append("no grain along y on F2.b0")
    if wrong:
        sys.exit("%s: %s (%s)" % (os.path.basename(sys.argv[2]), " and ".join(wrong), said))
    print("ok   %s: the grain runs along x and along y (%s)" % (os.path.basename(sys.argv[2]), said))


if __name__ == "__main__":
    main()
