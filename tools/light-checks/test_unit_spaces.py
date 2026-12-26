#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""unit-spaces.py on the texts of the bundles in small, each beside a near
miss that is right (mitcad#6881)."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "unit-spaces.py"
NBSP = "\u00a0"
MESSAGES = """const CamLengthMessage kCamLengthMessages[] = {
    // A lathe setup's bar.
    {"The bar (%1 mm) is thinner than "
     "the part (%2 mm).", "12"},
};
QString joined() { return QString(XX); }
"""
JOINED = MESSAGES.replace("XX", "kNoBreakSpace")
BAR = """// The bar (1 in) is thinner than the part (2 in).
void barTests() {
  const QString model = QStringLiteral("The bar (38.1 mm) is thinner than the part (40 mm).");
  CHECK(tip("in") == QStringLiteral("Turn: The bar (1.5@in) is thinner than the part (1.5748@in)."));
  CHECK(logged().contains(QStringLiteral("The bar (38.1 mm) is thinner than the part (40 mm).")));
  CHECK(!tip("in").contains(QStringLiteral("The bar (38.1 mm) is thinner")));
  CHECK(tip("in") != QStringLiteral("6.35 mm"));
}
"""
SCRIPT = """set nbsp '@'
command make.cam_generate
wait-log '^CAM generate Setup 2 failed: The bar [(]38[.]1 mm[)] is thinner than the part [(]40 mm[)][.]$' 60
wait-log '^Status warning: Could not .*Setup 2: The bar [(]1[.]5#in[)] is thinner than the part [(]1[.]5748#in[)][.]' 60
expect-no-log '^Status warning: The bar [(][0-9.]+ mm[)] is thinner than the part'
"""


class Spaces(lctest.Case):
    def told(self, before, work, target=None):
        self.base(before)
        if target:
            self.git("checkout", "-q", "base")
            self.commit(target)
            self.git("checkout", "-q", "work")
        self.commit(work)
        status, lines = self.check(CHECK, "--base", "base")
        found = self.findings(lines)
        self.assertEqual(status, 1 if found else 0, lines)
        self.assertFalse([line for line in lines if "skipped" in line], lines)
        return found

    def test_expected_texts_with_a_plain_space(self):
        """1280, the bar of a lathe setup: the target joins the two since
        the branch was cut."""
        found = self.told({"app/cam/CamMessages.cpp": MESSAGES.replace("XX", "' '")},
                          {"app/tests/bar.cpp": BAR.replace("@", " "),
                           "tools/ui-scripts/bar.mitcad-ui": SCRIPT.replace("@", NBSP).replace("#", " ")},
                          {"app/cam/CamMessages.cpp": JOINED})
        self.assertEqual([line.split(": Q: ")[0] for line in found], ["app/tests/bar.cpp:4", "tools/ui-scripts/bar.mitcad-ui:4"], found)
        self.assertIn("has a plain space before in, where the program shows U+00A0 (app/cam/CamMessages.cpp:3)", found[0])

    def test_expected_texts_as_the_program_shows_them(self):
        """The log's own lines, the model's texts and what must not be there
        keep the plain space."""
        found = self.told({"app/cam/CamMessages.cpp": JOINED},
                          {"app/tests/bar.cpp": BAR.replace("@", "\\u00a0"),
                           "tools/ui-scripts/bar.mitcad-ui": SCRIPT.replace("@", NBSP).replace("#", "${nbsp}")})
        self.assertEqual(found, [])

    def test_a_text_the_program_writes_with_a_plain_space(self):
        found = self.told({"app/cam/CamMessages.cpp": MESSAGES.replace("XX", "' '")},
                          {"app/tests/bar.cpp": BAR.replace("@", " ")})
        self.assertEqual(found, [])

    def test_a_literal_of_the_program(self):
        """A tr() with U+00A0 written as an escape; another sentence of the
        same unit is another text."""
        shown = 'QString words() { return tr("At most %1\\u00a0% of the mean chord."); }\n'
        test = 'void f() {\n  CHECK(words() == QStringLiteral("At most 12 % of the mean chord."));\n' \
               '  CHECK(other() == QStringLiteral("Between 12 % of the least chord."));\n}\n'
        found = self.told({"app/simulate/Aero.cpp": shown}, {"app/tests/aero.cpp": test})
        self.assertEqual([line.split(": Q: ")[0] for line in found], ["app/tests/aero.cpp:2"], found)

    def test_a_helper_that_reads_plain_spaces(self):
        """1270: the test's own helper turns the shown text's into plain ones."""
        helper = "QString plain(QString text) { return text.replace(QChar(0x00A0), QLatin1Char(' ')); }\n"
        found = self.told({"app/cam/CamMessages.cpp": JOINED},
                          {"app/tests/bar.cpp": helper + 'void f() {\n  CHECK(plain(tip()) == "The bar (1.5 in) is thinner than the part.");\n'
                                                         '  CHECK(tip() == "The bar (1.5 in) is thinner than the part.");\n}\n'})
        self.assertEqual([line.split(": Q: ")[0] for line in found], ["app/tests/bar.cpp:4"], found)

    def test_a_scripts_variable_with_a_plain_space(self):
        """1270 and 1274, `set nbsp ' '`: the wait never matched."""
        found = self.told({"tools/ui-scripts/a.mitcad-ui": "set nbsp ' '\nwait-idle\n"},
                          {"tools/ui-scripts/b.mitcad-ui": "wait-idle\nset nbsp ' '\n",
                           "tools/ui-scripts/c.mitcad-ui": f"set nbsp '{NBSP}'\n", "tools/ui-scripts/a.mitcad-ui": "set nbsp ' '\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("tools/ui-scripts/b.mitcad-ui:2: Q: the variable nbsp holds another character than U+00A0", found[0])


if __name__ == "__main__":
    lctest.main()
