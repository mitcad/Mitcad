#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""settings-catalogue.py on fixture sources with a small catalogue, and on
this repository's own (mitcad#6395)."""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "settings-catalogue.py"
CATALOGUE = "core/cloud/src/settings/catalogue.rs"
TEST = "core/cloud/src/tests/settings_catalogue.rs"
SOURCE = "app/framework/Part.cpp"
SPDX = "// SPDX-License-Identifier: MIT\n"
SETTINGS = SPDX + "#include <QSettings>\n"
# The keys that reached dev without a row, with the source of each.
REPORTED = {
    "sketch/projectBodyReferencesAsConstruction": "app/sketch/BodyReferenceConstruction.cpp",
    "view/messageBandTime": "app/framework/MessageBandTime.cpp",
    "trial/": "app/framework/TrialSettings.cpp",
}


def catalogue(*more):
    return "\n".join((SPDX + "const fn device(key: &'static str) -> Rule {", "}",
                      "pub const RULES: &[Rule] = &[",
                      '    secret("chat/api/"),',
                      '    synced("view", Switch, "view/animate", "Animate (the camera)"),',
                      "    synced(", '        "view",', "        Text,", '        "view/lights/",', '        "Lights",',
                      "    ),",
                      '    // device("commented/"),',
                      '    device("recentFiles"),',
                      '    device("printLibrary/hidden_*"),',
                      *more, "];", ""))


NOT_SETTINGS = (SPDX + "const NOT_SETTINGS: &[&str] = &[\n    \"image/png\",\n    \"mitcad/\",\n"
                "    \"sketch/tool\", // no \"stored/key\"\n];\n")
BASE = {CATALOGUE: catalogue(), TEST: NOT_SETTINGS}


class SettingsCatalogue(lctest.Case):
    def pairs(self, *args, root=None):
        """(`file:line`, key) of each finding; a clean tree exits 0."""
        status, lines = self.check(CHECK, *(args or ("--all",)), root=root)
        findings = self.findings(lines)
        self.assertEqual(status, 1 if findings else 0, lines)
        return [(line.split(": ")[0], re.search(r"`([^`]*)`", line).group(1)) for line in findings]

    def found(self, *args, root=None):
        """The same as {`file:line`: key}, for sources with a key a line."""
        return dict(self.pairs(*args, root=root))

    def keys(self, text):
        """The keys without a class of a source with this text."""
        self.write({**BASE, SOURCE: text})
        return sorted(key for _, key in self.pairs())

    def test_a_branch_that_adds_a_key_without_a_row(self):
        old = SETTINGS + 'auto a = QSettings().value("view/animate");\n'
        self.base({**BASE, SOURCE: old})
        self.assertEqual(self.found("--base", "base"), {})
        self.commit({SOURCE: old + 'auto b = QSettings().value("view/newChoice");\n'})
        self.assertEqual(self.found("--base", "base"), {SOURCE + ":4": "view/newChoice"})
        self.commit({CATALOGUE: catalogue('    device("view/newChoice"),')})
        self.assertEqual(self.found("--base", "base"), {})

    def test_a_new_file_not_yet_in_git(self):
        self.base(BASE)
        self.write({SOURCE: SETTINGS + 'const QString kChoice = QStringLiteral("fresh/choice");\n'})
        self.assertEqual(self.found("--base", "base"), {SOURCE + ":3": "fresh/choice"})

    def test_a_key_the_base_lacks_is_not_the_branchs(self):
        old = SETTINGS + 'auto a = QSettings().value("old/choice");\n'
        self.base({**BASE, SOURCE: old})
        self.commit({SOURCE: old + "// More.\n"})
        self.assertEqual(self.found("--base", "base"), {})
        self.assertEqual(self.found("--all"), {SOURCE + ":3": "old/choice"})
        self.commit({SOURCE: old + 'auto b = QSettings().value("new/choice");\n'})
        self.assertEqual(self.found("--base", "base"), {SOURCE + ":4": "new/choice"})

    def test_a_row_a_branch_takes_away(self):
        self.base({**BASE, SOURCE: SETTINGS + 'auto a = QSettings().value("recentFiles/last");\n'
                                              'auto b = QSettings().value("kept/choice");\n',
                   CATALOGUE: catalogue('    device("kept/"),')})
        self.commit({CATALOGUE: catalogue()})
        self.assertEqual(self.found("--base", "base"), {SOURCE + ":4": "kept/choice"})

    def test_a_branch_without_such_files(self):
        self.base({**BASE, SOURCE: SETTINGS})
        self.commit({"docs/part.md": "view/newChoice\n"})
        self.assertEqual(self.found("--base", "base"), {})

    def test_what_a_row_covers(self):
        self.assertEqual(self.keys(SETTINGS + 'f("view/animate"); f("view/lights/key"); f("chat/api/%1/url");\n'
                                              'f("printLibrary/hidden_rows"); f("view/lights/");\n'), [])
        self.assertEqual(self.keys(SETTINGS + 'f("view/animated"); f("commented/key"); f("printLibrary/other");\n'),
                         ["commented/key", "printLibrary/other", "view/animated"])

    def test_what_is_no_setting(self):
        self.assertEqual(self.keys(SETTINGS + 'f("image/png"); f("mitcad/any/thing"); f("sketch/tool");\n'
                                              'f("Two words/no key"); f("https://a.b"); f("plain"); f("a/");\n'
                                              '// f("comment/key");\n'), [])
        self.assertEqual(self.keys(SETTINGS + 'f("sketch/tools"); f("stored/key");\n'), ["sketch/tools", "stored/key"])

    def test_a_source_without_settings(self):
        # A group of the catalogue counts everywhere, another only beside QSettings.
        self.assertEqual(self.keys(SPDX + 'f("view/newChoice"); f("other/choice");\n'), ["view/newChoice"])

    def test_the_constants(self):
        self.assertEqual(self.keys(SETTINGS + 'const QString kOpenKey = QStringLiteral("openDesigns");\n'
                                              'constexpr char kRowsArray[] = "rows-kept";\n'
                                              'const QString kTitle = QStringLiteral("Title");\n'),
                         ["openDesigns", "rows-kept"])
        self.assertEqual(self.keys(SETTINGS + 'const QString kPlace = QStringLiteral("place/");\n'
                                              'f(kPlace + QStringLiteral("left")); f(kOther + "right");\n'),
                         ["place/left"])

    def test_the_folders_read(self):
        text = SETTINGS + 'f("fresh/choice");\n'
        self.write({**BASE, "app/tests/part.cpp": text, "app/cloud/tests/part.cpp": text, "core/part.cpp": text,
                    "app/part.md": text, "app/platform/macos/Part.mm": text, "app/Part.hpp": text})
        # One finding a key, at the first file.
        self.assertEqual(self.found(), {"app/Part.hpp:3": "fresh/choice"})
        self.assertEqual(self.found("--files", "app/platform/macos/Part.mm"),
                         {"app/platform/macos/Part.mm:3": "fresh/choice"})

    def test_a_missing_catalogue(self):
        self.write({SOURCE: SETTINGS})
        status, lines = self.check(CHECK, "--all")
        self.assertEqual(status, 2, lines)

    def test_run_all_runs_it(self):
        self.base({**BASE, SOURCE: SETTINGS})
        self.commit({SOURCE: SETTINGS + 'f("fresh/choice");\n'})
        status, lines = self.check("run-all.py", "--base", "base", "--only", "settings-catalogue")
        self.assertEqual(status, 1, lines)
        self.assertTrue(any("`fresh/choice`" in line for line in lines), lines)

    def test_the_reported_keys_without_their_rows(self):
        def repository(name):
            with open(os.path.join(lctest.REPO, name), encoding="utf-8") as handle:
                return handle.read()

        rows = repository(CATALOGUE)
        self.write({name: repository(name) for name in (TEST, *REPORTED.values())})
        self.write({CATALOGUE: rows})
        self.assertEqual(self.found(), {})
        for key, source in REPORTED.items():
            without = re.sub(r"^    (?:synced|device)\((?:[^()]*\s)?\"" + re.escape(key) + r"\"[^()]*\),\n", "", rows,
                             flags=re.MULTILINE)
            self.assertNotEqual(without, rows, key)
            self.write({CATALOGUE: without})
            found = self.found()
            self.assertEqual([place.split(":")[0] for place in found], [source], key)
            self.assertTrue(all(name.startswith(key) for name in found.values()), found)

    def test_every_source_of_this_repository(self):
        self.assertEqual(self.found("--all", root=lctest.REPO), {})


if __name__ == "__main__":
    lctest.main()
