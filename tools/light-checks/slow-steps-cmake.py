#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""CMake scripts with IN_LIST or slow-steps.cmake set their CMake version first (mitcad#6315, mitcad#6321).

A script run with `cmake -P` knows `if(... IN_LIST ...)` only under policy
CMP0057. CMake 3.28 (the build root's) leaves it unset in a script without
a cmake_minimum_required, and the test fails at once; CMake 4 always knows
it, so a run there cannot show the fault. The line has to come before an
IN_LIST of the script's own and before the include of
tools/cli/slow-steps.cmake, whose functions use IN_LIST: a function keeps
the policies of the place that defined it. slow-steps.cmake itself is only
included and takes its includer's policies: it needs no line. This check
reads the scripts as text, their comments left out.

  slow-steps-cmake.py [ROOT] [--base REF] [--files F...] [--all]

The files: the changed .cmake scripts under tools/, whole, or with --all
every one. Not seen: an include whose file name is in a variable, and an
IN_LIST in a quoted text (another script's, which this one writes). Run
with `python3 -I`.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "slow-steps-cmake"
# Only included, never run with `cmake -P`.
INCLUDED = "tools/cli/slow-steps.cmake"
# A quoted argument (kept: a '#' in it starts no comment), a bracket comment
# or a line comment.
TOKEN = re.compile(r'"(?:[^"\\]|\\.)*"|#\[(=*)\[.*?\]\1\]|#[^\n]*', re.DOTALL)
INCLUDE = re.compile(r'^[ \t]*include[ \t]*\(\s*"?(?:[^\s")]*/)?slow-steps\.cmake"?[\s)]', re.IGNORECASE | re.MULTILINE)
MINIMUM = re.compile(r"^[ \t]*cmake_minimum_required[ \t]*\(\s*VERSION\s", re.IGNORECASE | re.MULTILINE)
IN_LIST = re.compile(r"(?<![\w-])IN_LIST(?![\w-])")


def blanked(text, strings):
    """The text with its comments, and with `strings` its quoted arguments,
    as spaces: every place in it stays where it was."""
    return TOKEN.sub(lambda match: match.group() if match.group().startswith('"') and not strings
                     else re.sub(r"[^\n]", " ", match.group()), text)


def missing(text):
    """(line, what is there) of the first include of slow-steps.cmake or
    IN_LIST without a cmake_minimum_required before it, or None."""
    code = blanked(text, strings=True)
    needs = [(match.start(), what) for match, what in (
        (INCLUDE.search(blanked(text, strings=False)), "includes slow-steps.cmake"),
        (IN_LIST.search(code), "uses IN_LIST")) if match]
    if not needs:
        return None
    start, what = min(needs)
    minimum = MINIMUM.search(code)
    if minimum and minimum.start() < start:
        return None
    return text.count("\n", 0, start) + 1, what


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    files = selection.files(lambda name: name.startswith("tools/") and name.endswith(".cmake"),
                            lambda: lclib.walk(selection.root, "tools", (".cmake",)))
    findings = []
    for name in files:
        if name == INCLUDED:
            continue
        found = missing(lclib.read_text(selection.root, name))
        if found:
            line, what = found
            findings.append(f"{name}:{line}: {what} without a cmake_minimum_required before it, "
                            f"so it fails under CMake 3.28: cmake_minimum_required(VERSION 3.24) at the script's top")
    return lclib.report(CHECK, findings, "scripts with IN_LIST or slow-steps.cmake and no minimum CMake version")


if __name__ == "__main__":
    lclib.run(CHECK, main)
