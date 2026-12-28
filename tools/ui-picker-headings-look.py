#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The second row of an open drop-down's picture, its heading, in the
secondary text's colour (mitcad#7265, tools/ui-picker-headings-look-test.sh).

Usage: ui-picker-headings-look.py picture.png light|dark

The rows are the bands of lines with ink, at least 2:1 against the list's
ground (the picture's most common colour), the popup's frame left out. The
heading's strongest pixel, the middle of a bold stroke, must have at least
4.5:1 (docs/ui-reference/colors.md, rule 5; the disabled text's colour has
about 4.0:1) and no more than TextSecondary itself has there: a row in the
list's own text colour is not the heading. Prints what it measured; exits 1
when the picture does not show it. Only the standard library is used.
"""
import importlib.util
import os
import sys
from collections import Counter

# ColorRole::TextSecondary, app/framework/Theme.cpp.
SECONDARY = {"light": (0x4C, 0x52, 0x5C), "dark": (0xB4, 0xB8, 0xBE)}
TEXT_CONTRAST = 4.5
INK_CONTRAST = 2.0
FRAME = 4  # pixels at each edge: the popup's border


def image_stats():
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "ui-image-stats.py")
    spec = importlib.util.spec_from_file_location("ui_image_stats", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def luminance(color):
    channels = [c / 255 for c in color]
    linear = [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in channels]
    return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]


def contrast(a, b):
    high, low = sorted((luminance(a), luminance(b)), reverse=True)
    return (high + 0.05) / (low + 0.05)


def text_rows(path):
    """The ground, and each text row's strongest contrast from the top."""
    width, height, bpp, lines = image_stats().read_png(path)
    if width <= 2 * FRAME or height <= 2 * FRAME:
        raise SystemExit("FAIL: the picture is only %d x %d" % (width, height))
    counted = []
    for y in range(FRAME, height - FRAME):
        line = lines[y]
        counted.append(Counter(line[x * bpp:x * bpp + 3] for x in range(FRAME, width - FRAME)))
    ground = sum(counted, Counter()).most_common(1)[0][0]
    strength = {color: contrast(color, ground) for color in set().union(*counted)}
    rows, blank = [], 2
    for colors in counted:
        best = max(strength[color] for color in colors)
        if best < INK_CONTRAST:
            blank += 1
            continue
        if blank >= 2:  # one blank line can lie inside a letter (an i's dot)
            rows.append(best)
        else:
            rows[-1] = max(rows[-1], best)
        blank = 0
    return ground, rows


def main():
    if len(sys.argv) != 3 or sys.argv[2] not in SECONDARY:
        raise SystemExit("usage: ui-picker-headings-look.py picture.png light|dark")
    path, theme = sys.argv[1:]
    ground, rows = text_rows(path)
    print("ground #%s, rows %s" % (ground.hex(), " ".join("%.2f:1" % row for row in rows)))
    if len(rows) < 3:
        raise SystemExit("FAIL: %d text rows in the list, not a choice, a heading and its rows" % len(rows))
    if (luminance(ground) < 0.18) != (theme == "dark"):
        raise SystemExit("FAIL: the list's ground #%s is not the %s theme's" % (ground.hex(), theme))
    heading, most = rows[1], contrast(SECONDARY[theme], ground)
    if heading < TEXT_CONTRAST:
        raise SystemExit("FAIL: the heading has %.2f:1 on the list, under %.1f:1" % (heading, TEXT_CONTRAST))
    if heading > most + 0.1:
        raise SystemExit("FAIL: the heading has %.2f:1, more than the secondary text's %.2f:1" % (heading, most))
    print("ok   the heading has %.2f:1 on the %s list" % (heading, theme))


if __name__ == "__main__":
    main()
