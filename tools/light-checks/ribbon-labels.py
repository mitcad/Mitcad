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

It also measures the English labels the test holds to the room under the
icon (bundle-dev-1156: a new short label of 84 px): those of
the short label table (kShortLabels, kOwnContextLabels) and the Select
group's filters (kWholeInEnglish), in the labels' font (labelwidth.py). A
label over the 75 px is a finding, one within 3 px of it a `warning:`
line. In the branch's check only the entries on lines the branch changed
count; without fontconfig and without --font the measuring is skipped.

  ribbon-labels.py [ROOT] [--base REF] [--files F...] [--all] [--font FILE[:INDEX]...]

The branch's check runs when it changed a source file of app/, the layout
or the scan. Run with `python3 -I`.
"""

import importlib.util
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import labelwidth  # noqa: E402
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


def english_widths(root, selection, args):
    """The findings and warnings of the English labels held to the room."""
    try:
        measure = labelwidth.measure_of(args)
    except labelwidth.FontError as error:
        print(f"{CHECK}: the English labels' widths not measured: {error}")
        return [], []
    findings = []
    warnings = []
    changed = {}
    for label in labelwidth.ribbon_labels(root):
        if not label.whole_in_english:
            continue
        name, line = label.place
        if name not in changed:
            changed[name] = selection.lines(name)
        if changed[name] is not None and line not in changed[name]:
            continue
        text = labelwidth.shown(label.key[1])
        verdict, width = measure.verdict(text)
        what = f"{name}:{line}: en: {label.what}'s short label \"{text}\" is {width} px of {labelwidth.LIMIT}"
        if verdict == "FAIL":
            findings.append(what + ": over the room under its icon, which the test ribbon_label_fit holds it to "
                            "in English; use a shorter word")
        elif verdict == "WARN":
            warnings.append(what.replace(": en: ", ": warning: en: ", 1)
                            + f": within {labelwidth.MARGIN} px of the room")
    return findings, warnings


def main():
    parser = lclib.parser(__doc__.split("\n")[0])
    labelwidth.add_font_argument(parser)
    args = parser.parse_args()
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
    wide, warnings = english_widths(root, selection, args)
    for warning in warnings:
        print(warning)
    return lclib.report(CHECK, findings + wide,
                        "commands of the default layout without a label source, English labels over the room")


if __name__ == "__main__":
    lclib.run(CHECK, main)
