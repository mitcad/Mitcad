#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""ribbon-labels.py on a fixture app with the repository's own
tools/command-labels scan (mitcad#5410)."""

import json
import os
import shutil
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

FONT = os.path.join(lctest.REPO, "core", "model", "data", "fonts", "LiberationSans-Regular.ttf")

LAYOUT = {
    "version": 1,
    "tabs": [{"tab": "SOLID", "groups": [{"group": "CREATE", "entries": [
        {"command": "solid.named", "button": True}, "-", "solid.in_test_table",
        {"submenu": "More", "entries": ["solid.short_label", "solid.without_label"]}]}]}],
    "menus": [{"menu": "File", "entries": ["file.own_context"]}],
    "unplaced": ["test.driver_only"],
    "optional": ["solid.optional_without_label"],
}

DEFINITIONS = """// SPDX-License-Identifier: MIT
#include <QCoreApplication>
void defineNamed(CommandDef& def) {
  def.id = QStringLiteral("solid.named");
  def.name = QCoreApplication::translate("Commands", "Named");
}
"""

TEST = """// SPDX-License-Identifier: MIT
const CommandText kCommandTexts[] = {
    // Own short labels.
    {"solid.in_test_table", {"RibbonLabel", "In Table"}, {}},
};
"""

LABELS = """// SPDX-License-Identifier: MIT
const std::pair<const char*, const char*> kShortLabels[] = {
    {"solid.short_label", QT_TRANSLATE_NOOP("RibbonLabel", "Short")},
};

const OwnContextLabel kOwnContextLabels[] = {
    {"file.own_context", "DrawingRibbonLabel", QT_TRANSLATE_NOOP("DrawingRibbonLabel", "Own")},
};
"""


class RibbonLabels(lctest.Case):
    def fixture(self):
        self.write({"app/resources/layout/default.json": json.dumps(LAYOUT, indent=2) + "\n",
                    "app/framework/Definitions.cpp": DEFINITIONS,
                    "app/tests/ribbon_label_fit.cpp": TEST,
                    "app/framework/RibbonLabels.cpp": LABELS})
        scan = os.path.join(lctest.REPO, "tools", "command-labels", "command-labels.py")
        os.makedirs(os.path.join(self.root, "tools", "command-labels"))
        shutil.copy(scan, os.path.join(self.root, "tools", "command-labels", "command-labels.py"))

    def test_commands_without_a_label_source(self):
        self.fixture()
        status, lines = self.check("ribbon-labels.py", "--all")
        self.assertEqual(status, 1, lines)
        found = self.findings(lines)
        self.assertEqual([line.split(": ")[1] for line in found],
                         ["solid.optional_without_label", "solid.without_label"], lines)
        self.assertTrue(found[1].startswith("app/resources/layout/default.json:"), found[1])

    def test_a_definition_gives_the_label(self):
        self.fixture()
        more = DEFINITIONS + """void defineMore(CommandDef& def) {
  def.id = QStringLiteral("solid.without_label");
  def.name = QCoreApplication::translate("Commands", "Without");
}
void defineOptional(CommandDef& def) {
  def.id = QStringLiteral("solid.optional_without_label");
  def.name = QCoreApplication::translate("Commands", "Optional");
}
"""
        self.write({"app/framework/Definitions.cpp": more})
        status, lines = self.check("ribbon-labels.py", "--all")
        self.assertEqual(status, 0, lines)

    def test_a_branch_without_app_changes_is_not_read(self):
        self.fixture()
        self.base({"README.md": "x\n"})
        self.write({"README.md": "y\n"})
        status, lines = self.check("ribbon-labels.py", "--base", "base")
        self.assertEqual(status, 0, lines)
        self.assertIn("ribbon-labels: the branch changes no app source, layout or label scan", lines)

    def test_english_short_labels_over_the_room(self):
        # bundle-dev-1156: a new short label of the table wider than the
        # room under the icon, measured in the repository's
        # Liberation Sans (80 px there, 84 px in the checks' Noto Sans).
        self.fixture()
        old = '    {"solid.short_label", QT_TRANSLATE_NOOP("RibbonLabel", "Short")},\n'
        wide = old + '    {"solid.old_wide", QT_TRANSLATE_NOOP("RibbonLabel", "Momentaufnahme")},\n'
        labels = LABELS.replace(old, wide)
        self.base({"app/framework/RibbonLabels.cpp": labels})
        self.commit({"app/framework/RibbonLabels.cpp": labels.replace(wide, wide + (
            '    {"sheet.insert_parts", QT_TRANSLATE_NOOP("RibbonLabel", "Insert Sheet Parts")},\n'
            '    {"sheet.edit_rules", QT_TRANSLATE_NOOP("RibbonLabel", "Sheet Rules Edit")},\n'))})
        status, lines = self.check("ribbon-labels.py", "--base", "base", "--font", FONT)
        self.assertEqual(status, 1, lines)
        over = [line for line in self.findings(lines) if ": en: " in line and ": warning: " not in line]
        self.assertEqual(len(over), 1, lines)
        self.assertTrue(over[0].startswith("app/framework/RibbonLabels.cpp:5: en: sheet.insert_parts's short label "
                                           '"Insert Sheet Parts" is 80 px of 75'), over[0])
        warned = [line for line in lines if ": warning: en: " in line]
        self.assertEqual(len(warned), 1, lines)
        self.assertIn('sheet.edit_rules\'s short label "Sheet Rules Edit" is 74 px of 75', warned[0])
        # The whole tree: the label the branch did not add too.
        status, lines = self.check("ribbon-labels.py", "--all", "--font", FONT)
        over = [line for line in self.findings(lines) if ": en: " in line and ": warning: " not in line]
        self.assertEqual([line.split(": ")[2].split("'")[0] for line in over], ["solid.old_wide", "sheet.insert_parts"],
                         lines)


if __name__ == "__main__":
    lctest.main()
