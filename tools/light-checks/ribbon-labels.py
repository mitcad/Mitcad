#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Every command of the default layout has a toolbar label the label test finds (mitcad#5410).

The app.unit test ribbon_label_fit measures the label of every command of
app/resources/layout/default.json (its tabs, menus, `unplaced` and
`optional`) and fails for one whose label it cannot find
(bundle-dev-1012: a new command its sources named in a way the scan does
not read). A label comes, as the test looks it up, from the list
tools/command-labels writes from the commands' definitions (a name or a
short label), from the test's own table `kCommandTexts`
(app/tests/ribbon_label_fit.cpp), or from the short label table
(`shortLabelIds()`: kShortLabels and kOwnContextLabels of
app/framework/RibbonLabels.cpp). This check runs the same scan (the
worktree's tools/command-labels/command-labels.py, on app/ less its tests)
and names each command with none of them; the test driver's own commands
(`test.*`) have none and need none.

  ribbon-labels.py [ROOT] [--base REF] [--files F...] [--all]

The branch's check runs when it changed a source file of app/, the layout
or the scan. Run with `python3 -I`.
"""

import importlib.util
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "ribbon-labels"
LAYOUT = "app/resources/layout/default.json"
TEST = "app/tests/ribbon_label_fit.cpp"
LABELS = "app/framework/RibbonLabels.cpp"
SCAN = "tools/command-labels/command-labels.py"
RELEVANT = re.compile(r"^(app/.*\.(cpp|hpp|h|mm)|app/resources/layout/default\.json|tools/command-labels/.*)$")


def table_ids(text, table):
    """The ids of a C++ table `<table>[] = { {"<id>", ...}, ... };`."""
    match = re.search(re.escape(table) + r"\[\]\s*=\s*\{(.*?)\n\};", text, re.S)
    if not match:
        raise lclib.SetupError(f"no table {table}")
    return set(re.findall(r'^\s*\{\s*"([^"]+)"\s*,', match.group(1), re.M))


def load_scan(root):
    path = os.path.join(root, SCAN)
    spec = importlib.util.spec_from_file_location("command_labels", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root
    if not selection.files(lambda name: bool(RELEVANT.match(name)), lambda: [LAYOUT]):
        print(f"{CHECK}: the branch changes no app source, layout or label scan")
        return 0
    for name in (LAYOUT, TEST, LABELS, SCAN):
        if not os.path.isfile(os.path.join(root, name)):
            raise lclib.SetupError(f"no {name} in the worktree")
    scan = load_scan(root)
    ids = scan.layout_ids(os.path.join(root, LAYOUT))
    found = scan.scan([os.path.join(root, "app")], [os.path.join(root, "app", "tests")], ids)
    known = table_ids(lclib.read_text(root, TEST), "kCommandTexts")
    labels = lclib.read_text(root, LABELS)
    short = table_ids(labels, "kShortLabels") | table_ids(labels, "kOwnContextLabels")
    layout = lclib.read_text(root, LAYOUT)
    findings = []
    for command in sorted(ids):
        if command.startswith("test.") or command in found or command in known or command in short:
            continue
        at = layout.find(f'"{command}"')
        line = layout.count("\n", 0, at) + 1 if at >= 0 else 1
        findings.append(f"{LAYOUT}:{line}: {command}: no toolbar label the label test finds: give its "
                        f"definition a name the scan reads ({SCAN}) or add it to kCommandTexts in {TEST}")
    return lclib.report(CHECK, findings, "commands of the default layout without a label source")


if __name__ == "__main__":
    lclib.run(CHECK, main)
