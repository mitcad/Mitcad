#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Linux UI tests clear an earlier run's design locks in a fixed folder (mitcad#6085).

A Linux shell UI test whose design is in a folder under the build that is
the same in every run (`work=$root/build/ui-<test>`, not a `mktemp` one)
finds the design lock of a run that was stopped while the design was open,
and may take the design as open elsewhere (mitcad#6030). It calls
`ui_clear_design_locks "$work"` (tools/ui-test-lib.sh) before the first
line that names a design there. This check reads the scripts as text:

- a fixed folder is a variable whose value names a path under `build/`
  without `mktemp`, and every variable made of such a one
  (`file=$work/part.mitcad`);
- a design there is a word with such a variable that ends in `.mitcad`, one
  after `--open` or `--save`, or a `.mitcad` path in a UI script the test
  names (tools/ui-scripts/*.mitcad-ui) through a variable the test exports;
- the locks are cleared by `ui_clear_design_locks "$folder"` or by the
  folder removed whole (`rm -rf -- "${folder:?}"`), at an earlier line, for
  the design's folder or one it is made of;
- a script that a test runs with such a folder (`bash
  "$here/ui-<name>-look.sh" "$pictures"`) has it in its first argument.

  ui-design-locks.py [ROOT] [--base REF] [--files F...] [--all]

The files: the changed Linux shell UI scripts (tools/ui-*.sh; the macOS
ones clear their folder in ui_init), whole, or with --all every one. Not
seen: a UI script named only through a variable, a design saved under a
name without `.mitcad`. Run with `python3 -I`.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "ui-design-locks"
SCRIPT = re.compile(r"^tools/ui-(?!macos-|windows-)[\w-]+\.sh$")
# The library that defines ui_clear_design_locks: no test.
LIBRARY = "tools/ui-test-lib.sh"
ASSIGNMENT = re.compile(r"(?:^|(?<=[\s;(]))(\w+)=((?:\"(?:[^\"\\]|\\.)*\"|'[^']*'|\$\([^)]*\)|[^\s;\"'])*)")
BUILD_PATH = re.compile(r"/build(?:/|$|[\"'}])")
VARIABLE = re.compile(r"\$\{?(\w+)")
DESIGN_WORD = re.compile(r"[^\s\"'=]*\.mitcad(?![\w-])")
DESIGN_OPTION = re.compile(r"--(?:open|save)[ =]\"?([^\s\"]+)")
CLEARED = re.compile(r"^\s*ui_clear_design_locks\s+\"?\$\{?(\w+)(?::\?)?\}?\"?\s*(?:$|[;&|#])")
REMOVED = re.compile(r"^\s*rm\s+-rf\s+(?:--\s+)?\"?\$\{?(\w+)(?::\?)?\}?\"?\s*(?:$|[;&|#])")
UI_SCRIPT = re.compile(r"([\w-]+\.mitcad-ui)(?![\w-])")
CALLED = re.compile(r"/(ui-[\w-]+\.sh)\"?\s+\"?([^\s\"]+)")
FIRST_ARGUMENT = re.compile(r"^\"?\$(?:1|\{1(?:[:?}-].*)?)")


def code_lines(text):
    """(number, line) of the lines that are no comment."""
    return [(number, line) for number, line in enumerate(text.split("\n"), 1) if not line.lstrip().startswith("#")]


def variables(text):
    return set(VARIABLE.findall(text))


class Script:
    """A shell script's fixed folders, the designs in them and where it
    clears their locks. `given`: a test runs it with a fixed folder as its
    first argument."""

    def __init__(self, text, given=False):
        self.lines = code_lines(text)
        # A fixed variable: the variables its value is made of, and theirs.
        self.fixed = {}
        self.exported = set()
        for _, line in self.lines:
            for match in ASSIGNMENT.finditer(line):
                self.assign(match.group(1), match.group(2), given and match.start() == 0)
            exported = re.match(r"^\s*export\s+(.*)", line)
            if exported:
                self.exported.update(re.findall(r"(?:^|\s)(\w+)(?==|\s|$)", exported.group(1)))
        self.cleared = [(number, match.group(1)) for number, line in self.lines
                        for match in (CLEARED.match(line) or REMOVED.match(line),) if match]

    def assign(self, name, value, first_argument):
        if "mktemp" in value:
            return
        above = {used for used in variables(value) if used in self.fixed}
        if above or BUILD_PATH.search(value) or (first_argument and FIRST_ARGUMENT.match(value)):
            made_of = self.fixed.setdefault(name, {name})
            for used in above:
                made_of |= self.fixed[used]

    def designs(self, ui_script):
        """(line, folder's variable or None) of each design in a fixed
        folder; `ui_script(name)` is a UI script's text, or None."""
        for number, line in self.lines:
            for word in DESIGN_WORD.findall(line) + DESIGN_OPTION.findall(line):
                names = [name for name in VARIABLE.findall(word) if name in self.fixed]
                if names:
                    yield number, names[0]
                elif BUILD_PATH.search(word) and "mktemp" not in line:
                    yield number, None
            for name in UI_SCRIPT.findall(line):
                for _, step in code_lines(ui_script(name) or ""):
                    for word in DESIGN_WORD.findall(step):
                        for used in variables(word) & self.exported & set(self.fixed):
                            yield number, used

    def uncleared(self, ui_script):
        """The first design whose folder is not cleared before it."""
        for number, folder in sorted(self.designs(ui_script), key=lambda found: found[0]):
            made_of = self.fixed.get(folder, set())
            if not any(line < number and name in made_of for line, name in self.cleared):
                return number, folder
        return None

    def called(self):
        """The scripts it runs with a fixed folder as their first argument."""
        for _, line in self.lines:
            for name, argument in CALLED.findall(line):
                if variables(argument) & set(self.fixed) or BUILD_PATH.search(argument):
                    yield "tools/" + name


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root

    def every():
        return [name for name in lclib.walk(root, "tools", (".sh",)) if SCRIPT.match(name)]

    def ui_script(name):
        path = "tools/ui-scripts/" + name
        return lclib.read_text(root, path) if os.path.isfile(os.path.join(root, path)) else None

    # A UI script a branch changed may save a design now: the tests naming it.
    changed = set(selection.files(lambda name: name.endswith(".mitcad-ui"), lambda: []))
    changed = {os.path.basename(name) for name in changed}
    files = set(selection.files(lambda name: bool(SCRIPT.match(name)), every))
    if not files and not changed:
        print(f"{CHECK}: no Linux shell UI test to check")
        return 0
    texts = {name: lclib.read_text(root, name) for name in every()}
    files |= {name for name, text in texts.items() if changed & set(UI_SCRIPT.findall(text))}
    given = {}
    for name, text in texts.items():
        for called in Script(text).called():
            given.setdefault(called, set()).add(name)
    findings = []
    for name in sorted(files - {LIBRARY}):
        # A changed test's look script counts with it.
        for script in sorted({name} | {called for called, by in given.items() if name in by}):
            if script not in texts:
                continue
            found = Script(texts[script], script in given).uncleared(ui_script)
            if found:
                number, folder = found
                clear = f'`ui_clear_design_locks "${folder}"`' if folder else "ui_clear_design_locks"
                findings.append(f"{script}:{number}: a design in a folder under the build that is the same in every "
                                f"run, without an earlier run's design locks cleared before it: {clear} for its "
                                f"folder, or a mktemp folder")
    return lclib.report(CHECK, sorted(set(findings)), "design locks of an earlier run left in a UI test's folder")


if __name__ == "__main__":
    lclib.run(CHECK, main)
