// SPDX-License-Identifier: MIT
// Toolbar short labels in the terms of the commands' corrected names
// (mitcad#5093): mitcad#5062 corrected mistranslated command names in the
// Danish, Swedish, Dutch, Slovak, Slovenian, Lithuanian, Latvian and
// Estonian catalogues, while many short labels (context RibbonLabel) under
// the icons kept the old wording: a hem as a home page, a turntable as a
// record player, a balloon as a toy, an orthographic view as spelling, a
// tutorial as "read more", a router edge as a network router. Each label
// below shares its term with its command's name, has none of the old
// sense's words and is not left in English. Whether each label is whole
// under its icon is ribbon_label_fit's.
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
    std::fprintf(stderr, "translation_short_labels.cpp: %s\n", what.toUtf8().constData());
    ++failures;
  }
}

// A short label in a language: its source in the context RibbonLabel, the
// context and source of its command's name, the term (in lower case) both
// have, and the words (in lower case) of the sense the label had.
struct ShortLabel {
  const char* code;
  const char* label;
  const char* nameContext;
  const char* name;
  const char* term;
  const char* wrong[2];
};

const ShortLabel kLabels[] = {
    {"da", "Hem", "QObject", "Hem", "fals", {"hjem"}},
    {"da", "Punch", "QObject", "Punch", "stans", {"punch"}},
    {"da", "Kerf Cuts", "QObject", "Kerf Cuts", "bøjningssnit", {"kerf"}},
    {"da", "Nest Parts", "mitcad::MainWindow", "Nest Parts…", "nesting", {"læs mere"}},
    {"da", "Tutorials", "mitcad::MainWindow", "Tutorials…", "vejledning", {"læs mere"}},
    {"da", "Router Edge", "QObject", "Router Edge", "fræsning", {"router"}},
    {"da", "Ordinate", "DrawingTools", "Ordinate", "ordinat", {"ordnet"}},
    {"sv", "Hem", "QObject", "Hem", "fals", {"hem"}},
    {"sv", "Plane Cut", "QObject", "Plane Cut", "plansnitt", {"flygplan"}},
    {"sv", "Turntable", "mitcad::ViewController", "Turntable", "vridbord", {"skivspelare"}},
    {"sv", "Tutorials", "mitcad::MainWindow", "Tutorials…", "studier", {"läs in"}},
    {"sv", "Points Profile", "mitcad::MainWindow", "Points Profile", "punktprofil", {"poäng"}},
    {"sv", "Post Process", "mitcad::MainWindow", "Post Process…", "postprocess", {"efter"}},
    {"nl", "Hem", "QObject", "Hem", "omslag", {"thuis"}},
    {"nl", "Router Edge", "QObject", "Router Edge", "randfrezen", {"router"}},
    {"nl", "Facing", "mitcad::MainWindow", "Facing", "vlakfrezen", {"geconfronteerd"}},
    {"nl", "Construction", "QObject", "Construction", "constructie", {"bouw"}},
    {"nl", "Break", "DrawingTools", "Break", "onderbreking", {"pauze"}},
    {"nl", "Look At", "mitcad::ViewController", "Look At", "kijken naar", {"mij"}},
    {"sk", "Hem", "QObject", "Hem", "lem", {"domov"}},
    {"sk", "Construction", "QObject", "Construction", "pomocn", {"stavebn"}},
    {"sk", "Turntable", "mitcad::ViewController", "Turntable", "otáčanie", {"gramof"}},
    {"sk", "Orthographic", "mitcad::ViewController", "Orthographic", "ortografick", {"pravopis"}},
    {"sk", "Center of Mass", "mitcad::MainWindow", "Center of Mass", "ťažisko", {"centrum"}},
    {"sk", "Facing", "mitcad::MainWindow", "Facing", "čelné", {"tvárou"}},
    {"sl", "Hem", "QObject", "Hem", "zapognjen", {"domov"}},
    {"sl", "Turntable", "mitcad::ViewController", "Turntable", "vrtljiv", {"gramofon"}},
    {"sl", "Tutorials", "mitcad::MainWindow", "Tutorials…", "vadnic", {"vaje in vaje"}},
    {"sl", "Origins", "mitcad::MainWindow", "Origins", "izhodišč", {"poreklo"}},
    {"sl", "Facing", "mitcad::MainWindow", "Facing", "čelno", {"sooč"}},
    {"sl", "Clone Body", "QObject", "Clone Body", "kloniraj", {"klona"}},
    {"lt", "Hem", "QObject", "Hem", "atlank", {"pagrindinis"}},
    {"lt", "Construction", "QObject", "Construction", "pagalbin", {"statyb"}},
    {"lt", "Balloon", "DrawingTools", "Balloon", "pozicij", {"balion"}},
    {"lt", "Trace Image", "QObject", "Trace Image", "vektorizuoti", {"tęsti"}},
    {"lt", "Facing", "mitcad::MainWindow", "Facing", "nulygin", {"atvirum"}},
    {"lt", "Tangent Arc", "QObject", "Tangent Arc", "liestin", {"tangentas"}},
    {"lv", "Hem", "QObject", "Hem", "atloc", {"sākums"}},
    {"lv", "Box", "QObject", "Box", "kaste", {"lodziņ"}},
    {"lv", "Let It Hang", "QObject", "Let It Hang", "nokarāties", {"ļauj"}},
    {"lv", "Facing", "mitcad::MainWindow", "Facing", "plānē", {"saskaro"}},
    {"lv", "Surface Loft", "QObject", "Surface Loft", "profilu", {"bēniņi"}},
    {"lv", "Delete Face", "QObject", "Delete Face", "skaldn", {"seju"}},
    {"et", "Hem", "QObject", "Hem", "volt", {"kodu"}},
    {"et", "Facing", "mitcad::MainWindow", "Facing", "tasafrees", {"vaade"}},
    {"et", "Balloon", "DrawingTools", "Balloon", "positsioon", {"õhupall"}},
    {"et", "Datum", "DrawingTools", "Datum Label", "baas", {"kuup"}},
    {"et", "Interference", "QObject", "Interference", "kattuvus", {"häire"}},
    {"et", "Refold", "QObject", "Refold", "volti", {"korduvalt"}},
    {"vi", "Router Edge", "QObject", "Router Edge", "phay cạnh", {"định tuyến", "router"}},
    {"vi", "Balloon", "DrawingTools", "Balloon", "số vị trí", {"bóng"}},
    {"vi", "Turntable", "mitcad::ViewController", "Turntable", "bàn xoay", {"đĩa"}},
    {"vi", "Tutorials", "mitcad::MainWindow", "Tutorials…", "hướng dẫn", {"đọc"}},
    {"vi", "Orthographic", "mitcad::ViewController", "Orthographic", "vuông góc", {"chính tả"}},
};

void labelTests() {
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  for (const ShortLabel& entry : kLabels) {
    const QString code = QString::fromLatin1(entry.code);
    QTranslator catalogue;
    if (!catalogue.load(folder.filePath(QStringLiteral("mitcad_%1.qm").arg(code)))) {
      check(false, QStringLiteral("%1: the catalogue loads").arg(code));
      continue;
    }
    const QString source = QString::fromUtf8(entry.label);
    const QString label = catalogue.translate("RibbonLabel", entry.label);
    const QString name = catalogue.translate(entry.nameContext, entry.name);
    const QString term = QString::fromUtf8(entry.term);
    check(!label.isEmpty() && label != source, QStringLiteral("%1: %2's short label is translated").arg(code, source));
    check(name.toLower().contains(term),
          QStringLiteral("%1: %2's name \"%3\" has the term \"%4\"").arg(code, source, name, term));
    check(label.toLower().contains(term), QStringLiteral("%1: %2's short label \"%3\" has its name's term \"%4\"")
                                              .arg(code, source, label, term));
    for (const char* wrong : entry.wrong) {
      if (wrong == nullptr) {
        break;
      }
      check(!label.toLower().contains(QString::fromUtf8(wrong)),
            QStringLiteral("%1: %2's short label is named for what it does, not \"%3\"").arg(code, source, label));
    }
  }
}

#endif

} // namespace

int translationShortLabelsTests() {
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  failures = 0;
  labelTests();
  return failures;
#else
  std::fprintf(stderr, "translation_short_labels.cpp: note: the build has no catalogues; nothing to check\n");
  return 0;
#endif
}

MITCAD_UNIT_TEST(translationShortLabelsTests);
