#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Where the compositor put the Timeline's tooltips (mitcad#6192), for
tools/ui-timeline-tooltip-place-wayland-test.sh.

    timeline-tooltip-place-wayland-verify.py <log> <scale> <name>...

The log holds MitCad's lines and its protocol trace (WAYLAND_DEBUG=1). Each
driver step "timeline-tooltip-ask <name>" starts a part of it: in it MitCad
logs the cell's place in its window (logical pixels), and the compositor
answers the tooltip's xdg_popup with a configure event, the popup's place
in the same window (native pixels: `scale` to a logical one). The part's
last configure is where the tooltip is on the screen. It must be right above
the cell, 4 logical pixels between (2 native pixels of rounding allowed),
over the cell's column, and cover none of it. The window has no decoration
in the test, so both places start at the window's corner. Exit 1 with the
reason when a tooltip is not there or a name was never asked for.
"""
import re
import sys

STEP = re.compile(r"^TestDriver: line \d+: timeline-tooltip-ask (\S+)")
CELL = re.compile(r"^Timeline tooltip asked for (\S+): cell at (-?\d+),(-?\d+) (\d+)x(\d+) in its window")
# "[ 123.456] {Default Queue} xdg_popup#46.configure(1, 2, 3, 4)": '@' for
# '#' and no queue in older libwayland versions.
CONFIGURE = re.compile(r"xdg_popup[@#]\d+\.configure\((-?\d+), (-?\d+), (\d+), (\d+)\)")
GAP = 4
ROUNDING = 2


def parts(path):
    found = []
    with open(path, encoding="utf-8", errors="replace") as log:
        for line in log:
            if step := STEP.match(line):
                found.append({"name": step[1], "cell": None, "tip": None})
            elif not found:
                continue
            elif cell := CELL.match(line):
                if cell[1] == found[-1]["name"]:
                    found[-1]["cell"] = tuple(map(int, cell.groups()[1:]))
            elif tip := CONFIGURE.search(line):
                found[-1]["tip"] = tuple(map(int, tip.groups()))
    return found


def problem(part, scale):
    if part["cell"] is None:
        return "MitCad logged no place of the cell"
    if part["tip"] is None:
        return "the compositor placed no tooltip (no xdg_popup configure event)"
    left, top, width, height = (value * scale for value in part["cell"])
    x, y, tip_width, tip_height = part["tip"]
    places = "tooltip at %d,%d %dx%d, cell at %g,%g %gx%g" % (*part["tip"], left, top, width, height)
    if x < left + width and x + tip_width > left and y < top + height and y + tip_height > top:
        return "the tooltip covers the cell: " + places
    if x >= left + width or x + tip_width <= left:
        return "the tooltip is beside the cell: " + places
    if abs(top - (y + tip_height) - GAP * scale) > ROUNDING:
        return "the tooltip is not right above the cell: " + places
    return None


def main():
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    scale = float(sys.argv[2])
    found = parts(sys.argv[1])
    names = [part["name"] for part in found]
    failed = False
    if names != sys.argv[3:]:
        print("FAIL: asked for %s, expected %s" % (names, sys.argv[3:]))
        failed = True
    for part in found:
        wrong = problem(part, scale)
        if wrong:
            print("FAIL: %s: %s" % (part["name"], wrong))
            failed = True
        else:
            print("ok   %s: the compositor's place %d,%d %dx%d is right above the cell" % (part["name"], *part["tip"]))
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
