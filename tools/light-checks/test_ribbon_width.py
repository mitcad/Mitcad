#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""ribbon-width.py and labelwidth.py: the translated toolbar
labels of a fixture app's catalogues measured in the repository's own
Liberation Sans, and the measurement against the widths the label test
printed in bundle checks where the interface font is the one it ran in."""

import argparse
import json
import os
import shutil
import sys
import unittest
from xml.sax.saxutils import escape

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import labelwidth  # noqa: E402
import lctest  # noqa: E402

FONT = os.path.join(lctest.REPO, "core", "model", "data", "fonts", "LiberationSans-Regular.ttf")

LAYOUT = {
    "version": 1,
    "tabs": [{"tab": "SOLID", "groups": [{"group": "CREATE", "entries": [
        "solid.named", "solid.long", "solid.in_test_table", "solid.short_label"]}]}],
    "menus": [{"menu": "File", "entries": ["file.own_context"]}],
    "unplaced": ["test.driver_only"],
}

DEFINITIONS = """// SPDX-License-Identifier: MIT
#include <QCoreApplication>
void defineNamed(CommandDef& def) {
  def.id = QStringLiteral("solid.named");
  def.name = QCoreApplication::translate("Commands", "Named");
}
void defineLong(CommandDef& def) {
  def.id = QStringLiteral("solid.long");
  def.name = QCoreApplication::translate("Commands", "Insert Sheet Parts Panel");
}
"""

TEST = """// SPDX-License-Identifier: MIT
const CommandText kCommandTexts[] = {
    {"solid.in_test_table", {"RibbonLabel", "In Table"}, {}},
};

const Text kOwnButtons[] = {
    {"mitcad::RenderWorkspace", "Render All"},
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

# Widths at the labels' 10 px in Liberation Sans.
FITS = {"Named": "Benannt", "Insert Sheet Parts Panel": "Eine sehr lange Beschriftung", "In Table": "Tabelle",
        "Short": "Kurz", "Own": "Eigen", "Render All": "Alle"}


def catalogue(texts, kinds=None):
    """A catalogue of {(context, source): translation}, each message over
    four lines, so that a branch's change of one is a change of its lines."""
    kinds = kinds or {}
    contexts = {}
    for (context, source), text in texts.items():
        contexts.setdefault(context, []).append((source, text))
    out = ['<?xml version="1.0" encoding="utf-8"?>', '<!DOCTYPE TS>', '<TS version="2.1" language="de">']
    for context, entries in contexts.items():
        out += ["<context>", f"    <name>{escape(context)}</name>"]
        for source, text in entries:
            kind = kinds.get((context, source))
            attribute = f' type="{kind}"' if kind else ""
            out += ["    <message>", f"        <source>{escape(source)}</source>",
                    f"        <translation{attribute}>{escape(text)}</translation>", "    </message>"]
        out.append("</context>")
    out.append("</TS>")
    return "\n".join(out) + "\n"


def texts(changes=None):
    keys = {"Named": "Commands", "Insert Sheet Parts Panel": "Commands", "In Table": "RibbonLabel",
            "Short": "RibbonLabel", "Own": "DrawingRibbonLabel", "Render All": "mitcad::RenderWorkspace"}
    made = {(keys[source], source): text for source, text in FITS.items()}
    for source, text in (changes or {}).items():
        made[(keys[source], source)] = text
    return made


class RibbonWidth(lctest.Case):
    def fixture(self, catalogue_text):
        files = {"app/resources/layout/default.json": json.dumps(LAYOUT, indent=2) + "\n",
                 "app/framework/Definitions.cpp": DEFINITIONS,
                 "app/tests/ribbon_label_fit.cpp": TEST,
                 "app/framework/RibbonLabels.cpp": LABELS,
                 "app/translations/mitcad_de.ts": catalogue_text}
        scan = os.path.join(lctest.REPO, "tools", "command-labels", "command-labels.py")
        os.makedirs(os.path.join(self.root, "tools", "command-labels"))
        shutil.copy(scan, os.path.join(self.root, "tools", "command-labels", "command-labels.py"))
        self.base(files)

    def run_check(self, *args):
        return self.check("ribbon-width.py", "--base", "base", "--font", FONT, *args)

    def test_changed_labels_over_the_room_and_near_it(self):
        self.fixture(catalogue(texts()))
        # 80 px, 76.03 px (75 px is the room: not whole), 74.3 px.
        self.commit({"app/translations/mitcad_de.ts": catalogue(texts(
            {"Named": "Momentaufnahme", "Render All": "Schnappschüsse", "Short": "Sheet Rules Edit"}))})
        status, lines = self.run_check()
        self.assertEqual(status, 1, lines)
        found = [line for line in self.findings(lines) if ": warning: " not in line]
        self.assertEqual(len(found), 2, lines)
        self.assertIn('de: solid.named\'s label "Momentaufnahme" is 80 px of 75 ("Named" in English)', found[0])
        self.assertIn('de: the button Render All\'s label "Schnappschüsse" is 76 px of 75', found[1])
        self.assertTrue(found[0].startswith("app/translations/mitcad_de.ts:"), found[0])
        line = int(found[0].split(":")[1])
        with open(os.path.join(self.root, "app/translations/mitcad_de.ts"), encoding="utf-8") as handle:
            self.assertIn("Momentaufnahme", handle.read().split("\n")[line - 1])
        warned = [line for line in lines if ": warning: " in line]
        self.assertEqual(len(warned), 1, lines)
        self.assertIn('de: solid.short_label\'s label "Sheet Rules Edit" is 74 px of 75', warned[0])
        self.assertIn("within 3 px of the room", warned[0])

    def test_unchanged_labels_count_only_with_all(self):
        self.fixture(catalogue(texts({"Named": "Momentaufnahme"})))
        self.commit({"app/translations/mitcad_de.ts": catalogue(texts({"Named": "Momentaufnahme",
                                                                        "In Table": "Sofortbild"}))})
        status, lines = self.run_check()
        self.assertEqual(status, 0, lines)
        status, lines = self.run_check("--all")
        self.assertEqual(status, 1, lines)
        self.assertEqual(len(self.findings(lines)), 1, lines)

    def test_uncommitted_fill_against_head(self):
        self.fixture(catalogue(texts()))
        self.write({"app/translations/mitcad_de.ts": catalogue(texts({"Own": "Momentaufnahme"}))})
        status, lines = self.check("ribbon-width.py", "--base", "HEAD", "--font", FONT)
        self.assertEqual(status, 1, lines)
        self.assertIn("file.own_context", self.findings(lines)[0])

    def test_labels_the_test_does_not_hold(self):
        # English over the room (the language is not held), a vanished
        # message, English's own catalogue, an empty translation.
        wide = texts({"Insert Sheet Parts Panel": "Eine sehr lange Beschriftung",
                      "Named": "Momentaufnahme", "In Table": ""})
        self.fixture(catalogue(texts()))
        self.commit({"app/translations/mitcad_de.ts": catalogue(wide, {("Commands", "Named"): "vanished"}),
                     "app/translations/mitcad_en.ts": catalogue(texts({"Short": "Momentaufnahme"}))})
        status, lines = self.run_check("--all")
        self.assertEqual(status, 0, lines)
        self.assertEqual(self.findings(lines), [], lines)

    def test_english_at_the_edge_of_the_room(self):
        # "Momentaufnahme" (80 px) is over the room here and may be whole in
        # Windows' font: a translation over that is a warning, one that is
        # not wider is none.
        self.fixture(catalogue(texts()))
        definitions = DEFINITIONS.replace('"Named"', '"Momentaufnahme"')
        for text, count in (("Eine sehr lange Beschriftung", 1), ("Schnappschüsse", 0)):
            with self.subTest(text=text):
                self.commit({"app/framework/Definitions.cpp": definitions,
                             "app/translations/mitcad_de.ts": catalogue({("Commands", "Momentaufnahme"): text})})
                status, lines = self.run_check()
                self.assertEqual(status, 0, lines)
                warned = [line for line in lines if ": warning: " in line]
                self.assertEqual(len(warned), count, lines)
                if count:
                    self.assertIn(f'de: solid.named\'s label "{text}" is ', warned[0])
                    self.assertIn('px of 75, "Momentaufnahme" 80 px', warned[0])

    def test_no_catalogue_changed(self):
        self.fixture(catalogue(texts()))
        self.commit({"app/framework/Definitions.cpp": DEFINITIONS + "// more\n"})
        status, lines = self.run_check()
        self.assertEqual(status, 0, lines)
        self.assertIn("changes no catalogue", lines[-1])


class Measure(unittest.TestCase):
    def test_shown_label(self):
        self.assertEqual(labelwidth.shown("Mac&hine  Library…"), "Machine Library")
        self.assertEqual(labelwidth.shown("Fit && Finish..."), "Fit & Finish")

    def test_kerning_and_rounding(self):
        measure = labelwidth.Measure([(FONT, 0)])
        self.assertEqual(measure.width(""), 0)
        # The pair A V is kerned closer than its two letters apart.
        self.assertLess(measure.fixed("AV"), measure.fixed("A") + measure.fixed("V"))
        self.assertEqual(measure.width("Schnappschüsse"), 76)
        self.assertFalse(measure.whole("Schnappschüsse"))
        self.assertTrue(measure.whole("Schnappschuss"))

    def test_fonts_from_arguments(self):
        parser = argparse.ArgumentParser()
        labelwidth.add_font_argument(parser)
        measure = labelwidth.measure_of(parser.parse_args(["--font", FONT + ":0"]))
        self.assertEqual(len(measure.fonts), 1)
        self.assertEqual(measure.pixels, 10.0)


# Widths the label test printed in bundle checks (app.unit, Linux; the
# commands that failed again and again, and bundle-dev-1156's English label).
LOGGED = {
    "Insert Sheet Parts": 84,
    "Sestavové vazby": 76,
    "Възпроизвеждане": 90,
    "Pielāgota tabula": 76,
    "Kohandatud tabel": 84,
    "Snapshot Malajr": 76,
    "Hurtigt snapshot": 80,
    "Власна таблиця": 78,
    "Προσαρμ. πίνακας": 87,
    "Schnelle Momentaufnahme": 130,
    "Atvaizduoti viską": 78,
    "Multihenvisning": 75,
    "Markeringsfiltre": 75,
    "クイックスナップショット": 120,
}


class Calibration(unittest.TestCase):
    """Where fontconfig's interface font is the one the test measured in."""

    def test_the_logged_widths(self):
        try:
            fonts = labelwidth.find_fonts()
        except labelwidth.FontError as error:
            self.skipTest(str(error))
        if os.path.basename(fonts[0][0]) != "NotoSans-Regular.ttf":
            self.skipTest(f"the interface font here is {fonts[0][0]}, not the checks' Noto Sans")
        measure = labelwidth.Measure(fonts)
        for text, px in LOGGED.items():
            with self.subTest(text=text):
                self.assertEqual(measure.width(text), px)
                # Each failed in the test: none is whole, each a FAIL.
                self.assertEqual(measure.verdict(text)[0], "FAIL")


if __name__ == "__main__":
    lctest.main()
