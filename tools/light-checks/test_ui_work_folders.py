#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""ui-work-folders.py on fixture scripts and on this repository's own
(mitcad#7593, mitcad#7805)."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "ui-work-folders.py"
SCRIPT = "tools/ui-part-test.sh"
SHARED = "tools/ui-part-lib.sh"
LOOK = "tools/ui-part-look.sh"
HEAD = ('#!/usr/bin/env bash\n# SPDX-License-Identifier: MIT\nhere=$(cd "$(dirname "$0")" && pwd)\n'
        'root=$(cd "$here/.." && pwd)\n')
# The work folder, on line 5: as the tests had it, and as it is to be.
FOLDER = 'work=$(mktemp -d "$root/build/ui-part.XXXXXX")\n'
OLD = HEAD + FOLDER
NEW = HEAD + 'work=$(mktemp -d "${TMPDIR:-$root/build}/ui-part.XXXXXX") || exit 2\n'
# The same on line 6, with why it stays in the build folder.
STAYS = "# Work folder in the build tree, %s: why it is so.\n"
READ = HEAD + STAYS % "read after the run" + FOLDER
LARGE = HEAD + STAYS % "large files" + FOLDER
DESIGN = '"$cli" run steps.json --save "$work/part.mitcad"\n'
LIBRARY = '"$cli" library init "$work/parts" --id parts > /dev/null || ui_fail \'library init\'\n'
# How the tests' steps lead to the folder.
WAYS = (
    LIBRARY,
    'cli() {\n  "$cli" "$@" >> "$work/cli.log" 2>&1 || exit 1\n}\nexport MITCAD_PROJECTS_DIR=$work/projects\n'
    'shop=$MITCAD_PROJECTS_DIR/Shop\ncli project create "$shop" --design plate.mitcad\n',
    'make() {\n  local dir=$1 lib=$1/parts\n  "$cli" library add "$lib" "$dir/pin.mitcad" --id pin\n}\nmake "$work"\n',
    'for name in "$work/a" "$work/b"; do\n  (cd "$work" && "$cli" project init "$name")\ndone\n',
    # Only the cache is there.
    'export MITCAD_LIBRARIES_DIR=$work/cache\n"$cli" library fetch https://example.invalid/parts\n',
)


class UiWorkFolders(lctest.Case):
    def places(self, files, *args):
        """The findings' `file:line` with the files written; a clean tree exits 0."""
        self.write(files)
        status, lines = self.check(CHECK, *(args or ("--all",)))
        findings = self.findings(lines)
        self.assertEqual(status, 1 if findings else 0, lines)
        return [line.split(": ")[0] for line in findings]

    def test_the_old_form_and_the_new(self):
        for steps in WAYS:
            with self.subTest(steps=steps):
                self.assertEqual(self.places({SCRIPT: OLD + steps}), [SCRIPT + ":5"])
                self.assertEqual(self.places({SCRIPT: NEW + steps}), [])

    def test_a_work_folder_without_a_library(self):
        for folder in (FOLDER,
                       "work=$root/build/ui-part\nmkdir -p \"$work\"\n",
                       "work=${1:-$root/build/ui-part}\n",
                       # Named by its pictures, the design made there.
                       "pictures=$root/build/ui-part\nwork=$pictures/floating\n",
                       'build=$(cd "$(dirname "$UI_APP")/.." && pwd)\nwork=$(mktemp -d "$build/ui-part.XXXXXX")\n'):
            with self.subTest(folder=folder):
                self.assertEqual(self.places({SCRIPT: HEAD + folder + DESIGN}), [SCRIPT + ":5"])
        # The tests' own programs, and pictures alone, are no work folder.
        beside = ('cli=$root/build/dev/tools/cli/mitcad-cli\npictures=$root/build/ui-part-pictures\n'
                  'cp "$work/a.png" "$pictures"\n')
        self.assertEqual(self.places({SCRIPT: NEW + beside + DESIGN}), [])

    def test_a_shared_file_and_a_look(self):
        shared = 'parts_library() {\n  "$1" library index "$2/parts"\n}\n'
        sourced = '. "$here/ui-part-lib.sh"\nparts_library "$cli" "$work"\n'
        look = HEAD + 'work=${PART_WORK:-$1}\n' + LIBRARY
        given = 'pictures=$root/build/ui-part\nPART_WORK=$work bash "$here/ui-part-look.sh" "$pictures"\n'
        self.assertEqual(self.places({SHARED: shared, SCRIPT: OLD + sourced}), [SCRIPT + ":5"])
        self.assertEqual(self.places({SCRIPT: NEW + sourced}), [])
        # The look's pictures stay in the build folder, its library does not.
        self.assertEqual(self.places({LOOK: look, SCRIPT: NEW + given}), [])
        self.assertEqual(self.places({SCRIPT: NEW + given.replace("PART_WORK=$work ", "")}), [SCRIPT + ":6"])

    def test_no_finding(self):
        for steps in (DESIGN,
                      "ui_fail 'library init'\n# " + LIBRARY,
                      "cat > \"$work/note\" <<'END'\n" + LIBRARY + "END\n",
                      # The design it takes and the log are there, the library is not.
                      '"$cli" library add "$UI_DATA/parts" "$work/pin.mitcad" --id pin > "$work/cli.log"\n'):
            with self.subTest(steps=steps):
                self.assertEqual(self.places({SCRIPT: READ + steps}), [])
        self.assertEqual(self.places({"tools/ui-macos-part-test.sh": OLD + LIBRARY}), [])

    def test_why_a_folder_stays_and_a_comment_no_longer_needed(self):
        self.assertEqual(self.places({SCRIPT: READ + DESIGN}), [])
        self.assertEqual(self.places({SCRIPT: LARGE + LIBRARY}), [])
        # Pictures that a person reads are no reason to make a library there.
        self.assertEqual(self.places({SCRIPT: READ + LIBRARY}), [SCRIPT + ":6"])
        # No reason, and a comment that stands above something else.
        self.assertEqual(self.places({SCRIPT: HEAD + "# Work folder in the build tree.\n" + FOLDER}), [SCRIPT + ":6"])
        self.assertEqual(self.places({SCRIPT: NEW.replace("work=", STAYS % "large files" + "work=")}), [SCRIPT + ":5"])

    def test_the_scripts_a_branch_changed_and_those_that_use_them(self):
        user = OLD + '. "$here/ui-part-lib.sh"\nparts_library "$work"\n'
        self.base({"tools/ui-old-test.sh": OLD + LIBRARY, SHARED: "parts_library() {\n  :\n}\n", SCRIPT: user})
        self.assertEqual(self.places({}, "--base", "base"), [])
        self.commit({SHARED: 'parts_library() {\n  "$cli" library init "$1/parts" --id parts\n}\n'})
        self.assertEqual(self.places({}, "--base", "base"), [SCRIPT + ":5"])

    def test_every_ui_test_of_this_repository(self):
        status, lines = self.check(CHECK, "--all", root=lctest.REPO)
        self.assertEqual(status, 0, "\n".join(lines))


if __name__ == "__main__":
    lctest.main()
