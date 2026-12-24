#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""slow-steps-cmake.py on fixture scripts and on this repository's own
(mitcad#6315, mitcad#6321)."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "slow-steps-cmake.py"
SPDX = "# SPDX-License-Identifier: MIT\n"
MINIMUM = "cmake_minimum_required(VERSION 3.24)\n"
INCLUDE = 'include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")\n'
IN_LIST = "if(NOT part IN_LIST parts)\nendif()\n"
SCRIPT = "tools/cli/part-test.cmake"
# The scripts that had no such line (mitcad#6315, the last one mitcad#6321).
REPORTED = ("tools/cli/f3d-rounded-shell-wall-test.cmake", "tools/cli/f3d-relationship-slides-inside-copy-test.cmake",
            "tools/cli/build-timber-test.cmake")


class SlowStepsCmake(lctest.Case):
    def places(self, files, *args):
        """The findings' `file:line` with the files written; a clean tree exits 0."""
        self.write(files)
        status, lines = self.check(CHECK, *(args or ("--all",)))
        findings = self.findings(lines)
        self.assertEqual(status, 1 if findings else 0, lines)
        return [line.split(": ")[0] for line in findings]

    def test_a_script_without_the_line(self):
        self.assertEqual(self.places({SCRIPT: SPDX + INCLUDE}), [SCRIPT + ":2"])
        self.assertEqual(self.places({SCRIPT: SPDX + MINIMUM + INCLUDE}), [])

    def test_the_line_comes_before_the_include(self):
        self.assertEqual(self.places({SCRIPT: SPDX + INCLUDE + MINIMUM}), [SCRIPT + ":2"])

    def test_a_line_in_a_comment_does_not_count(self):
        self.assertEqual(self.places({SCRIPT: SPDX + "# " + MINIMUM + INCLUDE}), [SCRIPT + ":3"])
        self.assertEqual(self.places({SCRIPT: SPDX + "#[[\n" + MINIMUM + "]]\n" + INCLUDE}), [SCRIPT + ":5"])

    def test_other_ways_to_write_the_include(self):
        self.assertEqual(self.places({SCRIPT: SPDX + "if(DEFINED WORK)\n  " + INCLUDE + "endif()\n"}), [SCRIPT + ":3"])
        self.assertEqual(self.places({SCRIPT: SPDX + "INCLUDE(slow-steps.cmake)\n"}), [SCRIPT + ":2"])
        # A '#' in a quoted argument starts no comment.
        self.assertEqual(self.places({SCRIPT: SPDX + 'set(mark "#[[")\n' + INCLUDE}), [SCRIPT + ":3"])

    def test_no_finding_without_the_include(self):
        self.assertEqual(self.places({SCRIPT: SPDX + "# As slow-steps.cmake does.\n# " + INCLUDE,
                                      "tools/cli/other-test.cmake": SPDX + 'include("not-slow-steps.cmake")\n',
                                      "cmake/Part.cmake": SPDX + INCLUDE}), [])

    def test_a_script_with_in_list_of_its_own(self):
        self.assertEqual(self.places({SCRIPT: SPDX + IN_LIST}), [SCRIPT + ":2"])
        self.assertIn("uses IN_LIST", "\n".join(self.check(CHECK, "--all")[1]))
        self.assertEqual(self.places({SCRIPT: SPDX + IN_LIST + MINIMUM}), [SCRIPT + ":2"])
        self.assertEqual(self.places({SCRIPT: SPDX + MINIMUM + IN_LIST}), [])
        # As in the timber test: a quoted value before it.
        self.assertEqual(self.places({SCRIPT: SPDX + 'if(NOT "${a}=${b}" IN_LIST pairs)\nendif()\n'}), [SCRIPT + ":2"])
        # One finding a script, at the first of the two.
        self.assertEqual(self.places({SCRIPT: SPDX + IN_LIST + INCLUDE}), [SCRIPT + ":2"])
        self.assertEqual(self.places({SCRIPT: SPDX + INCLUDE + IN_LIST}), [SCRIPT + ":2"])

    def test_no_finding_for_other_uses_of_the_word(self):
        self.assertEqual(self.places({SCRIPT: SPDX + "# As IN_LIST does.\nset(IN_LIST_COUNT 0)\n"
                                      + 'message("not IN_LIST")\n'}), [])

    def test_a_line_in_a_quoted_text_does_not_count(self):
        self.assertEqual(self.places({SCRIPT: SPDX + 'file(WRITE child.cmake "\n' + MINIMUM + '")\n' + IN_LIST}),
                         [SCRIPT + ":5"])

    def test_slow_steps_itself_is_left_out(self):
        self.assertEqual(self.places({"tools/cli/slow-steps.cmake": SPDX + IN_LIST}), [])

    def test_the_scripts_a_branch_changed(self):
        self.base({"tools/cli/old-test.cmake": SPDX + INCLUDE, SCRIPT: SPDX + MINIMUM + INCLUDE})
        self.assertEqual(self.places({}, "--base", "base"), [])
        self.commit({SCRIPT: SPDX + INCLUDE})
        self.assertEqual(self.places({}, "--base", "base"), [SCRIPT + ":2"])

    def test_the_reported_scripts_without_their_line(self):
        for name in REPORTED:
            with open(os.path.join(lctest.REPO, name), encoding="utf-8") as handle:
                text = handle.read()
            self.assertIn(MINIMUM, text)
            self.assertEqual(self.places({name: text}, "--files", name), [])
            self.assertEqual(len(self.places({name: text.replace(MINIMUM, "")}, "--files", name)), 1, name)

    def test_every_script_of_this_repository(self):
        status, lines = self.check(CHECK, "--all", root=lctest.REPO)
        self.assertEqual(status, 0, "\n".join(lines))


if __name__ == "__main__":
    lctest.main()
