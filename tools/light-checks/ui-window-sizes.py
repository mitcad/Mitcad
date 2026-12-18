#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""UI test scripts ask for window sizes the test driver accepts (mitcad#5410).

The UI test driver refuses a `window-resize` or `native-resize` below its
minimum or above its maximum, and the test fails at that line when it runs
(bundle-dev-1006: `window-resize 640 440` in a new script). This check
reads the limits from the driver's own source
(app/framework/TestDriverDocumentWindows.cpp: `width < W || height < H ||
width > X || height > Y`) and every resize line of the scripts with two
numbers; a size given by a variable (`${W}`) is not checked.

  ui-window-sizes.py [ROOT] [--base REF] [--files F...] [--all]

The files: the changed `*.mitcad-ui` scripts, whole (a script fails at
any such line), or with --all every one under tools/. Run with
`python3 -I`.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "ui-window-sizes"
DRIVER = "app/framework/TestDriverDocumentWindows.cpp"
RESIZE = re.compile(r"^\s*(window-resize|native-resize)\s+(\S+)\s+(\S+)")
NUMBER = re.compile(r"^-?\d+(\.\d+)?$")


def limits(text):
    """(min width, min height, max width, max height) of the resize steps."""
    at = text.find('"window-resize"')
    if at < 0:
        raise lclib.SetupError(f"no window-resize step in {DRIVER}")
    rest = text[at:]
    low = re.search(r"width\s*<\s*(\d+)\s*\|\|\s*height\s*<\s*(\d+)", rest)
    high = re.search(r"width\s*>\s*(\d+)\s*\|\|\s*height\s*>\s*(\d+)", rest)
    if not low or not high:
        raise lclib.SetupError(f"the resize limits are not found in {DRIVER}")
    return int(low.group(1)), int(low.group(2)), int(high.group(1)), int(high.group(2))


def check_script(name, lines, bounds):
    min_w, min_h, max_w, max_h = bounds
    findings = []
    for number, line in enumerate(lines, 1):
        match = RESIZE.match(line)
        if not match or not NUMBER.match(match.group(2)) or not NUMBER.match(match.group(3)):
            continue
        width, height = float(match.group(2)), float(match.group(3))
        if width < min_w or height < min_h or width > max_w or height > max_h:
            findings.append(f"{name}:{number}: {match.group(1)} {match.group(2)} {match.group(3)}: the test driver "
                            f"takes widths {min_w} to {max_w} and heights {min_h} to {max_h}")
    return findings


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root
    files = selection.files(lambda name: name.endswith(".mitcad-ui"),
                            lambda: lclib.walk(root, "tools", (".mitcad-ui",)))
    if not files:
        print(f"{CHECK}: no UI test script to check")
        return 0
    if not os.path.isfile(os.path.join(root, DRIVER)):
        raise lclib.SetupError(f"no {DRIVER} in the worktree")
    bounds = limits(lclib.read_text(root, DRIVER))
    findings = []
    for name in files:
        findings += check_script(name, lclib.read_lines(root, name), bounds)
    return lclib.report(CHECK, findings, "window sizes the UI test driver refuses")


if __name__ == "__main__":
    lclib.run(CHECK, main)
