# SPDX-License-Identifier: MIT
"""boolean_times.py on a run's trace written here (mitcad#8149): of a boolean
made a second time the log shows the reason, which comes after all the
kernel's steps, however long the line is. No design and no mitcad-cli.

  python3 boolean-times-test.py
"""

import contextlib
import io
import sys

from boolean_times import TRACED, print_stages
from reported_designs import check

REASON = "the merge broke the result: made again without the merge"


def traced(steps):
    """A slow cut's line as geometry/src/boolean.cpp's PhaseTrace writes it:
    `steps` phases of the kernel, then the reason, then the rest."""
    kernel = " ".join(f"kernel-step-{i}=0.250000" for i in range(steps))
    return f"cut total=48.000000 targets=1368 tool=1368 {kernel} check=1.500000 {REASON} rest=24.000000"


def longest(line):
    """What the log says of the longest cut of a feature that made `line`, its
    rows put together. Each row is short: a log's reader may shorten a long
    one, and the reason was not to be read again."""
    said = io.StringIO()
    with contextlib.redirect_stdout(said):
        print_stages("cut", f"{TRACED}{line}\nTiming evaluate F86 combine: 53000.0 ms\n")
    before, further = "stage cut:   F86: the longest: ", "stage cut:   F86:     "
    rows = said.getvalue().splitlines()
    first = [i for i, row in enumerate(rows) if row.startswith(before)]
    check(len(first) == 1, f"one longest cut, not {len(first)}:\n{said.getvalue()}")
    shown = [rows[first[0]][len(before):]]
    for row in rows[first[0] + 1:]:
        if not row.startswith(further):
            break
        shown.append(row[len(further):])
    check(all(len(row) <= 300 for row in rows), f"a row over 300 characters:\n{said.getvalue()}")
    return " ".join(shown)


def told(lines):
    """What the log says of trace lines before a feature's end."""
    said = io.StringIO()
    with contextlib.redirect_stdout(said):
        print_stages("cut", "".join(f"{TRACED}{line}\n" for line in lines) + "Timing evaluate F86 combine: 53000.0 ms\n")
    return said.getvalue()


def main():
    line = traced(28)
    check(700 < len(line) < 1100, f"the line that fits has {len(line)} characters")
    check(longest(line) == line, f"a line of {len(line)} characters is not whole: {longest(line)}")

    line = traced(200)
    shown = longest(line)
    check(REASON in shown, f"the reason is not in the log: {shown}")
    check(shown.startswith("cut total=48.000000 targets=1368 tool=1368 "),
          f"the line's beginning is not in the log: {shown}")
    check(len(shown) < len(line) / 2, f"{len(shown)} of the line's {len(line)} characters are in the log")
    said = told(["broken merge: face 3 of 9 is refused", traced(28)])
    check("stage cut:   broken merge: face 3 of 9 is refused\n" in said,
          f"the face the merge broke is not in the log: {said}")
    print("ok   the reason of a boolean made twice is in the log")
    return 0


if __name__ == "__main__":
    sys.exit(main())
