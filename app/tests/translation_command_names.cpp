// SPDX-License-Identifier: MIT
// Command names that were machine translations of another sense
// (mitcad#5062): in Danish, Swedish, Dutch, Slovak, Slovenian, Lithuanian,
// Latvian and Estonian the names below said a children's drawing book,
// building works, turning left, a mixture, an honest surface, a web page or
// a web form, a network router, a bicycle, song lyrics, a purchase order,
// leisure, cleaning or a meeting, or kept English words and stray words of
// a web page. Sketch Rectangle was abbreviated in five languages
// (mitcad#6452). Each name is checked in every context that shows it (the
// command list, the menus, the panel's title), and the contexts of one name
// read the same.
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
    std::fprintf(stderr, "translation_command_names.cpp: %s\n", what.toUtf8().constData());
    ++failures;
  }
}

// A command's name in a language: the contexts that show it (the first
// one's translation is the name the others must equal) and the words, in
// lower case, of the sense it had ("." for an abbreviation).
struct Name {
  const char* code;
  const char* source;
  const char* contexts[3];
  const char* wrong[3];
};

const Name kNames[] = {
    {"da", "Drawing Book", {"mitcad::drawings::DrawingBookDialog"}, {"børn"}},
    {"da", "Drawing Book…", {"mitcad::MainWindow"}, {"børn"}},
    {"da", "Fade Bodies", {"QObject"}, {"pinterest", "organer", "fade"}},
    {"da", "Construction", {"QObject", "mitcad::MainWindow"}, {"byggeri", "anlæg"}},
    {"da", "Construction", {"Choice"}, {"byggeri", "anlæg"}},
    {"da", "Turn Facing", {"mitcad::MainWindow"}, {"venstre"}},
    {"da", "Raster Finishing", {"mitcad::MainWindow"}, {"efterbehandling"}},
    {"sv", "Construction", {"QObject", "mitcad::MainWindow"}, {"bygg-", " och "}},
    {"sv", "Construction", {"Choice"}, {"bygg-", " och "}},
    {"nl", "Lofted Flange", {"QObject"}, {"metaal", "lofted"}},
    {"nl", "Fair Surface", {"QObject"}, {"eerlijk"}},
    {"nl", "Blend", {"RibbonLabel"}, {"mengsel"}},
    {"nl", "Blend", {"Choice"}, {"mengsel"}},
    {"sk", "Fade Bodies", {"QObject"}, {"pinterest", "fade"}},
    {"sk", "Turn Facing", {"mitcad::MainWindow"}, {"otočte"}},
    {"sk", "Reset Home", {"mitcad::ViewController"}, {"stránk"}},
    {"sk", "Edit Form", {"QObject"}, {"formulár"}},
    {"sk", "Router Edge", {"QObject", "mitcad::MainWindow"}, {"smerovač"}},
    {"sl", "Cycle Bodies", {"mitcad::MainWindow"}, {"kolesa"}},
    {"sl", "Repair Mesh", {"QObject"}, {"za popravilo"}},
    {"sl", "Match Surface", {"QObject"}, {"primerjaj"}},
    {"lt", "Let It Hang", {"QObject", "mitcad::MainWindow"}, {"dainos", "let it"}},
    {"lt", "Split Body", {"QObject"}, {"dainos", "split"}},
    {"lt", "Split Face", {"QObject"}, {"dainos", "split"}},
    {"lt", "Fair Surface", {"QObject"}, {"sąžining"}},
    {"lt", "Explode Text", {"QObject", "mitcad::sketch::SketchItemList"}, {"eksploat"}},
    {"lt", "Bend Order", {"QObject"}, {"užsakym", "bend"}},
    {"lt", "Router Edge", {"QObject", "mitcad::MainWindow"}, {"maršrutizator", "edge"}},
    {"lv", "Point Cloud", {"QObject", "mitcad::MainWindow"}, {"weather", "condition"}},
    {"lv", "Contact Set", {"QObject"}, {"kontaktperson"}},
    {"lv", "Rest Machining", {"mitcad::MainWindow"}, {"atpūt"}},
    {"lv", "Router Edge", {"QObject", "mitcad::MainWindow"}, {"maršrutētāj"}},
    {"et", "Rest Machining", {"mitcad::MainWindow"}, {"rest "}},
    {"et", "Surface Sweep", {"QObject"}, {"puhast"}},
    {"et", "Hole Callout", {"mitcad::MainWindow", "DrawingTools"}, {"nimekiri"}},
    {"et", "Extend to Meet", {"QObject", "mitcad::sketch::SketchItemList"}, {"koosolek"}},
    // Written out: an abbreviation is for the toolbar's caption, a text of
    // its own (RibbonLabel, "Sketch Rect."; mitcad#6452).
    {"it", "Sketch Rectangle", {"DrawingTools"}, {"."}},
    {"uk", "Sketch Rectangle", {"DrawingTools"}, {"."}},
    {"es", "Sketch Rectangle", {"DrawingTools"}, {"."}},
    {"pt_PT", "Sketch Rectangle", {"DrawingTools"}, {"."}},
    {"lt", "Sketch Rectangle", {"DrawingTools"}, {"."}},
};

// Words of a web page or a lyrics site that no command name has, in any of
// these languages.
const char* const kCodes[] = {"da", "sv", "nl", "sk", "sl", "lt", "lv", "et"};
const char* const kStray[] = {"pinterest", "dainos žodžiai", "weather condition"};
const Name kStrayNames[] = {
    {"", "Fade Bodies", {"QObject"}, {}},
    {"", "Let It Hang", {"QObject", "mitcad::MainWindow"}, {}},
    {"", "Split Body", {"QObject"}, {}},
    {"", "Split Face", {"QObject"}, {}},
    {"", "Point Cloud", {"QObject", "mitcad::MainWindow"}, {}},
};

bool load(QTranslator& translator, const QString& code) {
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  const bool loaded = translator.load(folder.filePath(QStringLiteral("mitcad_%1.qm").arg(code)));
  check(loaded, QStringLiteral("%1: the catalogue loads").arg(code));
  return loaded;
}

void namesTests() {
  for (const Name& name : kNames) {
    const QString code = QString::fromLatin1(name.code);
    const QString source = QString::fromUtf8(name.source);
    QTranslator catalogue;
    if (!load(catalogue, code)) {
      continue;
    }
    const QString first = catalogue.translate(name.contexts[0], name.source);
    for (const char* context : name.contexts) {
      if (context == nullptr) {
        break;
      }
      const QString shown = catalogue.translate(context, name.source);
      check(!shown.isEmpty() && shown != source,
            QStringLiteral("%1: %2 is translated in %3").arg(code, source, QString::fromLatin1(context)));
      check(shown == first, QStringLiteral("%1: %2 reads the same in %3 (\"%4\") as in %5 (\"%6\")")
                                .arg(code, source, QString::fromLatin1(context), shown,
                                     QString::fromLatin1(name.contexts[0]), first));
      for (const char* wrong : name.wrong) {
        if (wrong == nullptr) {
          break;
        }
        check(!shown.toLower().contains(QString::fromUtf8(wrong)),
              QStringLiteral("%1: %2 is named for what it does, not \"%3\"").arg(code, source, shown));
      }
    }
  }
}

void strayTests() {
  for (const char* language : kCodes) {
    const QString code = QString::fromLatin1(language);
    QTranslator catalogue;
    if (!load(catalogue, code)) {
      continue;
    }
    for (const Name& name : kStrayNames) {
      for (const char* context : name.contexts) {
        if (context == nullptr) {
          break;
        }
        const QString shown = catalogue.translate(context, name.source).toLower();
        for (const char* stray : kStray) {
          check(!shown.contains(QString::fromUtf8(stray)),
                QStringLiteral("%1: %2 has no words of a web page (\"%3\")")
                    .arg(code, QString::fromUtf8(name.source), shown));
        }
      }
    }
  }
}

#endif

} // namespace

int translationCommandNamesTests() {
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  failures = 0;
  namesTests();
  strayTests();
  return failures;
#else
  std::fprintf(stderr, "translation_command_names.cpp: note: the build has no catalogues; nothing to check\n");
  return 0;
#endif
}

MITCAD_UNIT_TEST(translationCommandNamesTests);
