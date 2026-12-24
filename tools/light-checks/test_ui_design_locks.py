#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""ui-design-locks.py on fixture UI tests and on this repository's own
(mitcad#6085)."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "ui-design-locks.py"
CLEAR = 'ui_clear_design_locks "$work"\n'
HEAD = """#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
. "$here/ui-test-lib.sh"
"""
FIXED = HEAD + """work=$root/build/ui-chain
mkdir -p "$work"
"""
OPEN = """"$cli" run "$here/ui-scripts/chain.json" --save "$work/chain.mitcad" || exit 1
ui_start_app --ui=qt --open "$work/chain.mitcad"
"""


class UiDesignLocks(lctest.Case):
    def places(self, files, *args):
        """The findings' `file:line` with the files written; a clean tree exits 0."""
        self.write(files)
        status, lines = self.check(CHECK, *(args or ("--all",)))
        findings = self.findings(lines)
        self.assertEqual(status, 1 if findings else 0, lines)
        return [line.split(": ")[0] for line in findings]

    def test_a_fixed_folder_without_the_clearing(self):
        self.assertEqual(self.places({"tools/ui-chain-test.sh": FIXED + OPEN}), ["tools/ui-chain-test.sh:6"])
        self.assertEqual(self.places({"tools/ui-chain-test.sh": FIXED + CLEAR + OPEN}), [])

    def test_the_clearing_comes_before_the_design(self):
        self.assertEqual(self.places({"tools/ui-chain-test.sh": FIXED + OPEN + CLEAR}), ["tools/ui-chain-test.sh:6"])
        self.assertEqual(self.places({"tools/ui-chain-test.sh": FIXED + "# " + CLEAR + OPEN}),
                         ["tools/ui-chain-test.sh:7"])

    def test_the_clearing_is_for_the_designs_folder(self):
        other = 'other=$root/build/ui-other\nui_clear_design_locks "$other"\n'
        self.assertEqual(self.places({"tools/ui-chain-test.sh": FIXED + other + OPEN}), ["tools/ui-chain-test.sh:8"])

    def test_a_folder_removed_whole_is_clear_and_one_removed_at_the_end_is_not(self):
        removed = 'rm -rf -- "${work:?}"\n'
        self.assertEqual(self.places({"tools/ui-chain-test.sh": FIXED + removed + OPEN}), [])
        at_end = "trap 'ui_cleanup; rm -rf -- \"${work:?}\"' EXIT\n"
        self.assertEqual(self.places({"tools/ui-chain-test.sh": FIXED + at_end + OPEN}), ["tools/ui-chain-test.sh:7"])

    def test_a_design_through_other_variables(self):
        text = HEAD + """out=${1:-$here/../build/ui-sizes}
work=$out/ratio-1
file=$work/part.mitcad
ui_start_app --open "$file"
"""
        self.assertEqual(self.places({"tools/ui-sizes-test.sh": text}), ["tools/ui-sizes-test.sh:6"])
        self.assertEqual(self.places({"tools/ui-sizes-test.sh": text.replace("file=", CLEAR + "file=")}), [])
        # Named by --open alone.
        self.assertEqual(self.places({"tools/ui-sizes-test.sh": FIXED + 'ui_start_app --open "$work/$1"\n'}),
                         ["tools/ui-sizes-test.sh:6"])

    def test_no_finding_without_a_design_in_a_fixed_folder(self):
        self.assertEqual(self.places({
            "tools/ui-fresh-test.sh": HEAD + 'work=$(mktemp -d "$root/build/ui-fresh.XXXXXX")\n' + OPEN,
            "tools/ui-pictures-test.sh": FIXED + "export MITCAD_TEST_WORK=$work\n"
                                                 "export MITCAD_TEST_INPUT=$here/ui-scripts/pictures.mitcad-ui\n",
            "tools/ui-scripts/pictures.mitcad-ui": "# saves no part.mitcad\nscreenshot '${MITCAD_TEST_WORK}/a.png'\n",
            "tools/ui-macos-chain-test.sh": FIXED + OPEN}), [])

    def test_a_design_the_ui_script_saves(self):
        test = FIXED + "export MITCAD_TEST_WORK=$work\n{}export MITCAD_TEST_INPUT=$here/ui-scripts/saves.mitcad-ui\n"
        script = {"tools/ui-scripts/saves.mitcad-ui": "type-path '${MITCAD_TEST_WORK}/saved.mitcad'\n"}
        self.assertEqual(self.places({**script, "tools/ui-saves-test.sh": test.format("")}),
                         ["tools/ui-saves-test.sh:7"])
        self.assertEqual(self.places({**script, "tools/ui-saves-test.sh": test.format(CLEAR)}), [])

    def test_a_look_that_a_test_runs_with_its_folder(self):
        test = HEAD + 'pictures=$root/build/ui-look-pictures\nbash "$here/ui-one-look.sh" "$pictures" || exit 1\n'
        look = HEAD + 'DIR=${1:?usage: tools/ui-one-look.sh <dir>}\n%sui_start_app --open "$DIR/empty.mitcad"\n'
        self.assertEqual(self.places({"tools/ui-look-pictures-test.sh": test, "tools/ui-one-look.sh": look % ""}),
                         ["tools/ui-one-look.sh:5"])
        self.assertEqual(self.places({"tools/ui-one-look.sh": look % 'ui_clear_design_locks "$DIR"\n'}), [])
        # Run by hand only: its folder is the caller's.
        self.assertEqual(self.places({"tools/ui-look-pictures-test.sh": HEAD, "tools/ui-one-look.sh": look % ""}), [])

    def test_the_changed_tests_and_those_of_a_changed_ui_script(self):
        saves = FIXED + "export MITCAD_TEST_WORK=$work\nexport MITCAD_TEST_INPUT=$here/ui-scripts/saves.mitcad-ui\n"
        self.base({"tools/ui-old-test.sh": FIXED + OPEN, "tools/ui-new-test.sh": HEAD,
                   "tools/ui-saves-test.sh": saves, "tools/ui-scripts/saves.mitcad-ui": "wait-idle\n"})
        self.assertEqual(self.places({}, "--base", "base"), [])
        self.commit({"tools/ui-new-test.sh": FIXED + OPEN,
                     "tools/ui-scripts/saves.mitcad-ui": "type-path '${MITCAD_TEST_WORK}/saved.mitcad'\n"})
        self.assertEqual(self.places({}, "--base", "base"), ["tools/ui-new-test.sh:6", "tools/ui-saves-test.sh:7"])

    def test_every_linux_ui_test_of_this_repository(self):
        status, lines = self.check(CHECK, "--all", root=lctest.REPO)
        self.assertEqual(status, 0, "\n".join(lines))


if __name__ == "__main__":
    lctest.main()
