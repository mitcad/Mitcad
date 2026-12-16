// SPDX-License-Identifier: MIT
// Command tooltips and CAM, weld and Build terms of the Danish, Swedish,
// Dutch, Slovak, Slovenian, Lithuanian, Latvian and Estonian catalogues
// that were machine translations of another sense (mitcad#5146): a human
// face for a body's face, a shopping basket, a cradle or a manger for a
// machine's tool crib, a network router and a computing bit for a CNC
// router and its cutter, board shoes for board feet, English weld names.
// Swedish construction geometry is not the word of the design, and Latvian
// names the design and the file in one way across the catalogue.
#include "UnitTests.hpp"

#include <cstdio>

#include <QDir>
#include <QString>
#include <QTranslator>

namespace {

#ifdef MITCAD_TEST_TRANSLATIONS_DIR

int failures = 0;

void check(bool condition, const QString& what) {
  if (!condition) {
    std::fprintf(stderr, "translation_command_tooltips.cpp: %s\n", what.toUtf8().constData());
    ++failures;
  }
}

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

bool load(QTranslator& translator, const QString& code) {
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  const bool loaded = translator.load(folder.filePath(QStringLiteral("mitcad_%1.qm").arg(code)));
  check(loaded, QStringLiteral("%1: the catalogue loads").arg(code));
  return loaded;
}

void textTests() {
  for (const Text& text : kTexts) {
    const QString code = QString::fromLatin1(text.code);
    const QString source = QString::fromUtf8(text.source);
    QTranslator catalogue;
    if (!load(catalogue, code)) {
      continue;
    }
    const QString shown = catalogue.translate(text.context, text.source);
    check(!shown.isEmpty() && shown != source,
          QStringLiteral("%1: \"%2\" is translated in %3").arg(code, source, QString::fromLatin1(text.context)));
    for (const char* wrong : text.wrong) {
      if (wrong == nullptr) {
        break;
      }
      check(!shown.toLower().contains(QString::fromUtf8(wrong)),
            QStringLiteral("%1: \"%2\" says what it is, not \"%3\"").arg(code, source, shown));
    }
  }
}

void weldTests() {
  for (const char* language : kCodes) {
    const QString code = QString::fromLatin1(language);
    QTranslator catalogue;
    if (!load(catalogue, code)) {
      continue;
    }
    for (const char* weld : kWelds) {
      const QString shown = catalogue.translate("DrawingTools", weld);
      check(!shown.isEmpty() && !shown.toLower().contains(QStringLiteral("flare")),
            QStringLiteral("%1: the weld type %2 has a name of the language, not \"%3\"")
                .arg(code, QString::fromLatin1(weld), shown));
    }
  }
}

void constructionTests() {
  QTranslator catalogue;
  if (!load(catalogue, QStringLiteral("sv"))) {
    return;
  }
  const QString first = catalogue.translate(kConstruction[0], "Construction");
  for (const char* context : kConstruction) {
    const QString shown = catalogue.translate(context, "Construction");
    check(shown == first, QStringLiteral("sv: Construction reads the same in %1 (\"%2\") as in QObject (\"%3\")")
                              .arg(QString::fromLatin1(context), shown, first));
    check(!shown.isEmpty() && !shown.toLower().contains(QStringLiteral("konstruktion")),
          QStringLiteral("sv: Construction in %1 is not the word of the design (\"%2\")")
              .arg(QString::fromLatin1(context), shown));
  }
}

#endif

} // namespace

int translationCommandTooltipsTests() {
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  failures = 0;
  textTests();
  weldTests();
  constructionTests();
  return failures;
#else
  std::fprintf(stderr, "translation_command_tooltips.cpp: note: the build has no catalogues; nothing to check\n");
  return 0;
#endif
}

MITCAD_UNIT_TEST(translationCommandTooltipsTests);
