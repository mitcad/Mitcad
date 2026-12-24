#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""ui-log-pipes.py on fixture scripts and on this repository's own
(mitcad#6474)."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "ui-log-pipes.py"
HEAD = "#!/usr/bin/env bash\n# SPDX-License-Identifier: MIT\nset -uo pipefail\n"
SCRIPT = "tools/ui-part-test.sh"
SINCE = 'tail -n +$((UI_MARK + 1)) "$UI_LOG" | '
# The forms the tests had (mitcad#6474), each on line 4.
REPORTED = (
    SINCE + 'grep -q "^Timeline filter saved" &&\n  ui_fail "a body\'s filter was saved"\n',
    SINCE + 'grep -qF -- "$1" && ui_fail "$2: \'$1\' logged"\n',
    'tail -n +"$from" "$UI_LOG" | grep -qE "Preview marker direction $1 Slide [XYZ]:" &&\n  ui_fail "$3"\n',
    '    tail -n +"${from:-1}" "$UI_LOG" | grep -q "^Start page hidden" &&\n      ui_fail "left ($title)"\n',
    "if " + SINCE + 'grep -q "Appearance walnut_veneer texture .* refused"; then\n  ui_fail "refused"\nfi\n',
    "if " + SINCE + 'grep -qE "cannot read|is not drawn|is left out"; then\n  ui_fail "missing"\nfi\n',
    'since_mark | grep "Drawing point 2 at" | grep -qv "turned down" &&\n  ui_fail "taken"\n',
)


class UiLogPipes(lctest.Case):
    def places(self, files, *args):
        """The findings' `file:line` with the files written; a clean tree exits 0."""
        self.write(files)
        status, lines = self.check(CHECK, *(args or ("--all",)))
        findings = self.findings(lines)
        self.assertEqual(status, 1 if findings else 0, lines)
        return [line.split(": ")[0] for line in findings]

    def test_the_reported_forms(self):
        for text in REPORTED:
            with self.subTest(text=text):
                self.assertEqual(self.places({SCRIPT: HEAD + text}), [SCRIPT + ":4"])

    def test_other_ways_to_write_it(self):
        for text in (SINCE + "\\\n  grep -q x && ui_fail y\n", SINCE.rstrip() + "\n  grep -q x && ui_fail y\n",
                     SINCE + "grep -q x && { cat log; ui_fail y; }\n", "if " + SINCE + "grep -F -q x; then ui_fail y; fi\n",
                     'cat "$UI_LOG" | grep -q x && fail y\n'):
            with self.subTest(text=text):
                self.assertEqual(self.places({SCRIPT: HEAD + text}), [SCRIPT + ":4"])

    def test_without_pipefail_the_form_is_right(self):
        self.assertEqual(self.places({SCRIPT: HEAD.replace("set -uo pipefail", "set -u") + REPORTED[0]}), [])

    def test_no_finding(self):
        for text in ('ui_expect_none "x" "y"\n',
                     'grep -q x < <(tail -n +5 "$UI_LOG") && ui_fail y\n',
                     # Red, not green, when the writer dies: such a check is noticed.
                     SINCE + 'grep -q x || ui_fail y\n',
                     "if ! " + SINCE + "grep -q x; then\n  ui_fail y\nfi\n",
                     SINCE + "grep -q x && break\n",
                     'grep x "$UI_LOG" | tail -1 | grep -q y && ui_fail z\n',
                     'echo "$files" | grep -qE "a|b" && { echo "$files"; ui_fail z; }\n',
                     "sed -n 2,4p \"$FILE\" | grep -qv x && ui_fail z\n",
                     "# " + SINCE + "grep -q x && ui_fail y\n",
                     "echo 'a | grep -q x && ui_fail y'\n"):
            with self.subTest(text=text):
                self.assertEqual(self.places({SCRIPT: HEAD + text}), [])

    def test_only_the_ui_tests_scripts(self):
        self.assertEqual(self.places({"tools/other.sh": HEAD + REPORTED[1], "tools/a/ui-x.sh": HEAD + REPORTED[1]}), [])

    def test_the_scripts_a_branch_changed(self):
        self.base({"tools/ui-old-test.sh": HEAD + REPORTED[1], SCRIPT: HEAD})
        self.assertEqual(self.places({}, "--base", "base"), [])
        self.commit({SCRIPT: HEAD + REPORTED[1]})
        self.assertEqual(self.places({}, "--base", "base"), [SCRIPT + ":4"])

    def test_every_ui_test_of_this_repository(self):
        status, lines = self.check(CHECK, "--all", root=lctest.REPO)
        self.assertEqual(status, 0, "\n".join(lines))


if __name__ == "__main__":
    lctest.main()
