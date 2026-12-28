#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""ui-layout-passes.py on fixture scripts and on this repository's own
(mitcad#7620)."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "ui-layout-passes.py"
SCRIPT = "tools/ui-part-test.sh"
LOOP = 'for chrome in docked floating; do\n  ui_layout_pass "$chrome" || continue\n'
# As the draft analysis look test compared its two windows.
REPORTED = ('kept=()\n' + LOOP + '  kept+=("$(sed -n \'s/^Print overlay: \\(.*\\); legend/\\1/p\' "$UI_LOG" | tail -1)")\n'
            'done\nif [ "${kept[0]}" = "${kept[1]}" ]; then\n  echo same\nfi\n')
PICTURE = LOOP + '  cp "$work/look.png" "$work/$chrome-look.png"\ndone\n'
SIZES = "declare -A size\n" + LOOP + '  size[$chrome]=$(wc -c < "$file")\ndone\n'


class UiLayoutPasses(lctest.Case):
    def places(self, text, *args):
        """The findings' lines with the script written; a clean one exits 0."""
        self.write({SCRIPT: text})
        status, lines = self.check(CHECK, *(args or ("--all",)))
        findings = self.findings(lines)
        self.assertEqual(status, 1 if findings else 0, lines)
        return [int(line.split(":")[1]) for line in findings]

    def test_what_another_run_s_pass_left(self):
        for text, at in ((REPORTED, [6]),
                         (SIZES + '[ "${size[docked]}" -gt "${size[floating]}" ] || ui_fail y\n', [6, 6]),
                         (PICTURE + 'cmp -s "$work/docked-look.png" "$work/floating-look.png" && ui_fail y\n', [5, 5])):
            with self.subTest(text=text):
                self.assertEqual(self.places(text), at)

    def test_no_finding(self):
        for text in (
                # The first item is the run's own; two items a pass, compared after it.
                REPORTED.replace("${kept[1]}", "$wanted"),
                "kept=()\n" + LOOP + '  kept+=("$a")\n  kept+=("$b")\ndone\n[ "${kept[0]}" = "${kept[1]}" ] || ui_fail y\n',
                # How many items a loop of the body adds is not in the text.
                "kept=()\n" + LOOP + '  for start in made again; do\n    kept+=("$start")\n  done\ndone\necho "${kept[1]}"\n',
                # An item made before the loop.
                REPORTED.replace("kept=()", 'kept=("$first")'),
                # Both passes in each run: no ui_layout_pass.
                REPORTED.replace('  ui_layout_pass "$chrome" || continue\n', ""),
                # Read in a run that has the pass.
                PICTURE + 'if ui_layout_part docked; then\n  cmp "$work/docked-look.png" "$old"\nfi\n',
                PICTURE + LOOP + '  cmp "$work/$chrome-look.png" "$work/docked-look.png"\ndone\n',
                # The file is made before the loop, for both.
                'cp "$look" "$work/docked-look.png"\n' + PICTURE + 'cmp "$work/docked-look.png" "$old"\n',
                PICTURE + 'ui_start_app --chrome=floating --open "$work/other.mitcad"\n'):
            with self.subTest(text=text):
                self.assertEqual(self.places(text), [])

    def test_the_scripts_a_branch_changed(self):
        self.base({SCRIPT: PICTURE, "tools/ui-old-test.sh": REPORTED})
        self.assertEqual(self.places(REPORTED, "--base", "base"), [6])

    def test_every_ui_test_of_this_repository(self):
        status, lines = self.check(CHECK, "--all", root=lctest.REPO)
        self.assertEqual(status, 0, "\n".join(lines))


if __name__ == "__main__":
    lctest.main()
