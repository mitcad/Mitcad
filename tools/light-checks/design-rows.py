#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""No design row that fails on purpose goes into a bundle (mitcad#5410).

A row of the f3d designs test (tools/cli/f3d-designs/<id>.txt) with
`departure fails: <item>` makes the test fail when that item departs from
the file's state: a worker's tool to keep a run's bodies, which costs a
bundle check's corpus part when it is left in (bundle-dev-1018). This
check names each such line the branch added.

  design-rows.py [ROOT] [--base REF] [--files F...] [--all]

The lines: those the branch added to the rows (with --files and --all,
every line of the files). Run with `python3 -I`.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "design-rows"
ROWS = "tools/cli/f3d-designs/"
FAILS = re.compile(r"^\s*departure fails\s*:")


def is_row(name):
    return name.startswith(ROWS) and name.endswith(".txt") and "/" not in name[len(ROWS):]


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root
    files = selection.files(is_row, lambda: lclib.walk(root, ROWS.rstrip("/"), (".txt",)))
    findings = []
    for name in files:
        counted = selection.lines(name)
        for number, line in enumerate(lclib.read_lines(root, name), 1):
            if FAILS.match(line) and (counted is None or number in counted):
                findings.append(f"{name}:{number}: {line.strip()}: the row fails on purpose; take the line out "
                                "before the branch goes into a bundle")
    return lclib.report(CHECK, findings, "design rows that fail on purpose")


if __name__ == "__main__":
    lclib.run(CHECK, main)
