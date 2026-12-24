#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Windows UI tests set no variable Ui-StartApp sets again (mitcad#6347).

`Ui-StartApp` (tools/ui-windows-lib.ps1) gives the application its
environment: it sets some variables whatever they were (the recovery
folder, the settings folder, the logs) and others only where the test has
not (`if (-not $env:X) { $env:X = ... }`). A test that sets one of the
first kind itself runs without what it asked for: the recovery copy went to
the library's folder, and the test counted the records in its own. This
check reads those variables from the function's text and finds each line of
a script that starts the application with Ui-StartApp and sets, or removes,
one of them. Such a test sets the library's own variable instead
($script:UiAutosave, $script:UiThumbnails, ...) or takes a switch of
Ui-StartApp's.

  ui-windows-env.py [ROOT] [--base REF] [--files F...] [--all]

The files: every tools/ui-windows-*.ps1 when the library changed, else the
changed ones, whole (a change of either side makes the fault). The
installer's test, which runs MitCad in other ways too, sets its own.
Run with `python3 -I`.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "ui-windows-env"
LIBRARY = "tools/ui-windows-lib.ps1"
NAME = r"([A-Za-z_][A-Za-z0-9_]*)"
ASSIGNED = re.compile(r"\$env:" + NAME + r"\s*=(?!=)", re.I)
# Set only where the test has not set it.
KEPT = re.compile(r"-not\s+\$env:" + NAME + r"\b", re.I)
CHANGES = [
    ASSIGNED,
    re.compile(r"\b(?:Set-Item|New-Item|Remove-Item|Set-Content|Clear-Item)\b[^#;|]*?\bEnv:\\?" + NAME, re.I),
    re.compile(r"\bSetEnvironmentVariable\(\s*['\"]" + NAME + r"['\"]", re.I),
]
TEST = re.compile(r"tools/ui-windows-[^/]*[.]ps1$")
STARTS = re.compile(r"\bUi-StartApp\b", re.I)


def code(line):
    """The line without a comment that takes all of it."""
    return "" if line.lstrip().startswith("#") else line


def overwritten(text):
    """The variables (upper case) Ui-StartApp sets whatever they were."""
    lines = text.splitlines()
    start = next((i for i, line in enumerate(lines) if re.match(r"function\s+Ui-StartApp\b", line, re.I)), None)
    if start is None:
        raise lclib.SetupError(f"no function Ui-StartApp in {LIBRARY}")
    end = next((i for i in range(start + 1, len(lines)) if lines[i].startswith("}")), len(lines))
    names = set()
    for line in map(code, lines[start:end]):
        kept = {name.upper() for name in KEPT.findall(line)}
        names.update(name.upper() for name in ASSIGNED.findall(line) if name.upper() not in kept)
    if not names:
        raise lclib.SetupError(f"Ui-StartApp in {LIBRARY} sets no variable this check can read")
    return names


def check_script(name, lines, names):
    if not any(STARTS.search(code(line)) for line in lines):
        return []
    findings = []
    for number, line in enumerate(lines, 1):
        for pattern in CHANGES:
            for variable in pattern.findall(code(line)):
                if variable.upper() in names:
                    findings.append(f"{name}:{number}: {variable}: Ui-StartApp sets it again, so this has no effect; "
                                    f"set the library's own variable or leave the line out ({LIBRARY})")
    return findings


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root

    def every():
        return [name for name in lclib.walk(root, "tools", (".ps1",)) if TEST.match(name)]

    files = selection.files(lambda name: bool(TEST.match(name)), every)
    if LIBRARY in files:
        files = every()
    files = [name for name in files if name != LIBRARY]
    if not files:
        print(f"{CHECK}: no Windows UI test to check")
        return 0
    if not os.path.isfile(os.path.join(root, LIBRARY)):
        raise lclib.SetupError(f"no {LIBRARY} in the worktree")
    names = overwritten(lclib.read_text(root, LIBRARY))
    findings = []
    for name in files:
        findings += check_script(name, lclib.read_lines(root, name), names)
    return lclib.report(CHECK, findings, "variables Ui-StartApp overwrites")


if __name__ == "__main__":
    lclib.run(CHECK, main)
