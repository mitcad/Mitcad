// SPDX-License-Identifier: MIT
// Command tooltips and CAM, weld and Build terms of the Danish, Swedish,
// Dutch, Slovak, Slovenian, Lithuanian, Latvian and Estonian catalogues
// that were machine translations of another sense (mitcad#5146): a human
// face for a body's face, a shopping basket, a cradle or a manger for a
// machine's tool crib, a network router and a computing bit for a CNC
// router and its cutter, board shoes for board feet, English weld names.
// Swedish construction geometry is not the word of the design, and Latvian
// names the design and the file in one way across the catalogue.
#include "TranslationCatalogues.hpp"
#include "UnitTests.hpp"

#include <QString>
#include <QTranslator>

namespace {

mitcad::tests::CatalogueChecks checks("translation_command_tooltips.cpp");

// A text in a language, its context and the words (lower case) of the sense
// it had.
struct Text {
  const char* code;
  const char* context;
  const char* source;
  const char* wrong[3];
};

const char kFaces[] = "A 3D curve where a sketch's curves fall onto faces, projected along a direction";
const char kExtrude[] = "Pushes sketch profiles or a planar face into a solid";

const Text kTexts[] = {
    // The tool crib: a manger, a shopping basket, cradles, cots.
    {"da", "mitcad::CamToolLibraryDialog", "Tool Cribs", {"krybbe"}},
    {"da", "mitcad::CamToolLibraryDialog", "Add to Crib", {"kurv"}},
    {"sv", "mitcad::CamToolLibraryDialog", "Add to Crib", {"varukorg"}},
    {"nl", "mitcad::CamToolLibraryDialog", "Tool Cribs", {"cribs", "kopen"}},
    {"sk", "mitcad::CamToolLibraryDialog", "Tool Cribs", {"kolísk"}},
    {"lt", "mitcad::CamToolLibraryDialog", "Tool Cribs", {"lopš"}},
    {"lv", "mitcad::CamToolLibraryDialog", "Tool Cribs", {"gultiņ"}},
    {"lv", "mitcad::CamToolLibraryDialog", "Add to Crib", {"groz"}},
    // The router: a network router, a computing bit.
    {"da", "mitcad::CamMachinesDialog", "Router bit", {"routerbit"}},
    {"sv", "mitcad::CamMachinesDialog", "Router bit", {"routerbit"}},
    {"sv", "mitcad::CamMachinesDialog", "Router", {"router"}},
    {"nl", "mitcad::CamMachinesDialog", "Router bit", {"routerbeetje"}},
    {"nl", "mitcad::CamMachinesDialog", "Router", {"router"}},
    {"sl", "mitcad::CamMachinesDialog", "Router", {"usmerjevalnik"}},
    {"sl", "mitcad::CamMachinesDialog", "Router bit", {"usmerjevalnik", "bit"}},
    {"et", "mitcad::CamMachinesDialog", "Router bit", {"ruuter", "bitt"}},
    // Board feet: board shoes, table legs.
    {"sl", "QObject", "Board Feet", {"čevlj"}},
    {"et", "QObject", "Board Feet", {"lauajal"}},
    // Weld types: English, a guess.
    {"et", "DrawingTools", "Flare Bevel", {"kalle"}},
    // Tooltips: a human face, a material, an object, the wrong sketch.
    {"lv", "QObject", kFaces, {"sej"}},
    {"lt", "QObject", kFaces, {"veid"}},
    {"sk", "QObject", kFaces, {"tvár", "náčrt"}},
    {"lv", "QObject", kExtrude, {"materiāl", "nospiež"}},
    {"et", "QObject", kExtrude, {"visand", "objekt"}},
    {"sk", "QObject", kExtrude, {"náčrt", "tlačí"}},
    {"nl", "QObject", kExtrude, {"solide", "duwt"}},
    // Latvian: the design is modelis, the file fails (the glossary).
    {"lv", "mitcad::MainWindow", "New Design", {"dizain"}},
    {"lv", "QObject", "New Design", {"dizain"}},
    {"lv", "mitcad::MainWindow", "Design1", {"dizain"}},
    {"lv", "DrawingTools", "The Design", {"dizain"}},
    {"lv", "QObject", "Each design comes in whole and follows its file", {"dizain", "datn"}},
};

const char* const kCodes[] = {"da", "sv", "nl", "sk", "sl", "lt", "lv", "et"};
// The weld types that kept their English name.
const char* const kWelds[] = {"Flare V", "Flare Bevel"};
// Swedish: construction geometry in every context that shows it, the same
// text, not konstruktion (the design).
const char* const kConstruction[] = {"QObject", "mitcad::MainWindow", "Choice", "mitcad::BrowserController"};

void textTests() {
  for (const Text& text : kTexts) {
    const QString code = QString::fromLatin1(text.code);
    const QString source = QString::fromUtf8(text.source);
    const QTranslator* catalogue = CATALOGUE(code);
    if (catalogue == nullptr) {
      continue;
    }
    const QString shown = catalogue->translate(text.context, text.source);
    CHECK(!shown.isEmpty() && shown != source,
          QStringLiteral("%1: \"%2\" is translated in %3").arg(code, source, QString::fromLatin1(text.context)));
    for (const char* wrong : text.wrong) {
      if (wrong == nullptr) {
        break;
      }
      CHECK(!shown.toLower().contains(QString::fromUtf8(wrong)),
            QStringLiteral("%1: \"%2\" says what it is, not \"%3\"").arg(code, source, shown));
    }
  }
}

void weldTests() {
  for (const char* language : kCodes) {
    const QString code = QString::fromLatin1(language);
    const QTranslator* catalogue = CATALOGUE(code);
    if (catalogue == nullptr) {
      continue;
    }
    for (const char* weld : kWelds) {
      const QString shown = catalogue->translate("DrawingTools", weld);
      CHECK(!shown.isEmpty() && !shown.toLower().contains(QStringLiteral("flare")),
            QStringLiteral("%1: the weld type %2 has a name of the language, not \"%3\"")
                .arg(code, QString::fromLatin1(weld), shown));
    }
  }
}

void constructionTests() {
  const QTranslator* catalogue = CATALOGUE(QStringLiteral("sv"));
  if (catalogue == nullptr) {
    return;
  }
  const QString first = catalogue->translate(kConstruction[0], "Construction");
  for (const char* context : kConstruction) {
    const QString shown = catalogue->translate(context, "Construction");
    CHECK(shown == first, QStringLiteral("sv: Construction reads the same in %1 (\"%2\") as in QObject (\"%3\")")
                              .arg(QString::fromLatin1(context), shown, first));
    CHECK(!shown.isEmpty() && !shown.toLower().contains(QStringLiteral("konstruktion")),
          QStringLiteral("sv: Construction in %1 is not the word of the design (\"%2\")")
              .arg(QString::fromLatin1(context), shown));
  }
}

} // namespace

int translationCommandTooltipsTests() {
  return checks.run([] {
    textTests();
    weldTests();
    constructionTests();
  });
}

MITCAD_UNIT_TEST(translationCommandTooltipsTests);
