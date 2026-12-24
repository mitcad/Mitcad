#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""UI tests' "this was not logged" checks that can pass although it was (mitcad#6474).

Under `set -o pipefail`, `tail … "$UI_LOG" | grep -q … && ui_fail` (or the
same as `if …; then ui_fail`) may skip ui_fail for a line that is there:
grep -q ends at the first match, the writer before it dies of SIGPIPE when
it still has something to write, and the pipeline's status is not 0.
ui_expect_none of tools/ui-test-lib.sh, or `grep -q … < <(…) && ui_fail`,
has no such pipeline.

  ui-log-pipes.py [ROOT] [--base REF] [--files F...] [--all]

The files: the changed tools/ui-*.sh, whole, or with --all every one; only
those that set pipefail. A writer whose output is a few lines written at
once (echo, printf, tail -1, head, a sed that prints given lines, tr) has
ended before grep does and is no finding. Not seen: a failure further than
the line after the pipeline. Run with `python3 -I`.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "ui-log-pipes"
PIPEFAIL = re.compile(r"^\s*set\s+-\w*o\s+pipefail\b", re.MULTILINE)
QUIET = re.compile(r"^\s*grep\s+(?:-\w+\s+)*-\w*q")
# The writers whose whole output is there before grep ends.
SHORT = re.compile(r"^(?:echo|printf|head|tr|tail\s+(?:-n\s+)?-?\d+|sed\s+-n\s+['\"]?\d+(?:,\d+)?p)(?=\s|['\"]|$)")
FAILS = re.compile(r"^\s*(?:\{\s*(?:.*;\s*)?)?(?:ui_)?fail\b")


def parts(line):
    """The line's (separator before it, text) at each `|`, `||`, `&&` and
    `;` outside quotes, from its start."""
    out, start, separator, quote, i = [], 0, "", "", 0
    while i < len(line):
        c = line[i]
        if c == "\\" and quote != "'":
            i += 2
            continue
        if quote:
            if c == quote:
                quote = ""
        elif c in "'\"":
            quote = c
        elif c in "|;" or line.startswith("&&", i):
            found = line[i:i + 2] if line[i:i + 2] in ("||", "&&") else c
            out.append((separator, line[start:i]))
            separator, start = found, i + len(found)
            i = start
            continue
        i += 1
    out.append((separator, line[start:]))
    return out


def logical_lines(text):
    """(line number, text) with a line that ends in `|` or a backslash
    joined to the next; comment lines left out."""
    out, held, first = [], "", 0
    for number, line in enumerate(text.split("\n"), 1):
        if not held and line.lstrip().startswith("#"):
            continue
        first = first if held else number
        held += line
        if held.endswith("\\"):
            held = held[:-1] + " "
        elif not re.search(r"(?<!\|)\|\s*$", held):
            out.append((first, held))
            held = ""
    if held:
        out.append((first, held))
    return out


def findings_of(text):
    """The numbers of the lines with such a pipeline."""
    if not PIPEFAIL.search(text):
        return []
    lines, out = logical_lines(text), []
    for at, (number, line) in enumerate(lines):
        cut = parts(line)
        after = lines[at + 1][1] if at + 1 < len(lines) else ""
        for i, (separator, stage) in enumerate(cut):
            if separator != "|" or not QUIET.match(stage):
                continue
            writer = re.sub(r"^\s*(?:(?:if|elif|while|then|do|\{|\()\s+)*", "", cut[i - 1][1])
            if SHORT.match(writer):
                continue
            first = i
            while first and cut[first][0] == "|":
                first -= 1
            start = cut[first][1].strip()
            following = cut[i + 1][0] if i + 1 < len(cut) else ""
            # The rest of the line behind that separator, whole.
            then = "".join(mark + stage for mark, stage in cut[i + 1:])[len(following):]
            if following == "&&":
                failed = FAILS.match(then if then.strip() else after)
            elif following == ";" and re.match(r"(?:if|elif)\s+(?!!)", start):
                then = re.sub(r"^\s*then\b", "", then)
                failed = FAILS.match(then if then.strip() else after)
            else:
                failed = None
            if failed:
                out.append(number)
    return out


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    files = selection.files(lambda name: re.fullmatch(r"tools/ui-[^/]*\.sh", name),
                            lambda: lclib.walk(selection.root, "tools", (".sh",)))
    findings = [f"{name}:{number}: a line that is there can be missed: grep -q ends at the match, the writer before it "
                f"dies of SIGPIPE and pipefail skips the failure; use ui_expect_none, or grep -q … < <(…)"
                for name in files for number in findings_of(lclib.read_text(selection.root, name))]
    return lclib.report(CHECK, findings, "\"not logged\" checks that can pass although the line is there")


if __name__ == "__main__":
    lclib.run(CHECK, main)
