// SPDX-License-Identifier: MIT
// Command names that were machine translations of another sense
// (mitcad#5062): in Danish, Swedish, Dutch, Slovak, Slovenian, Lithuanian,
// Latvian and Estonian the names below said a children's drawing book,
// building works, turning left, a mixture, an honest surface, a web page or
// a web form, a network router, a bicycle, song lyrics, a purchase order,
// leisure, cleaning or a meeting, or kept English words and stray words of
// a web page. Each name is checked in every context that shows it (the
// command list, the menus, the panel's title), and the contexts of one name
// read the same.
#include "TranslationCatalogues.hpp"
#include "UnitTests.hpp"

#include <QString>
#include <QTranslator>

namespace {

mitcad::tests::CatalogueChecks checks("translation_command_names.cpp");

using Name = mitcad::tests::CatalogueName;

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

void strayTests() {
  for (const char* language : kCodes) {
    const QString code = QString::fromLatin1(language);
    const QTranslator* catalogue = CATALOGUE(code);
    if (catalogue == nullptr) {
      continue;
    }
    for (const Name& name : kStrayNames) {
      for (const char* context : name.contexts) {
        if (context == nullptr) {
          break;
        }
        const QString shown = catalogue->translate(context, name.source).toLower();
        for (const char* stray : kStray) {
          CHECK(!shown.contains(QString::fromUtf8(stray)),
                QStringLiteral("%1: %2 has no words of a web page (\"%3\")")
                    .arg(code, QString::fromUtf8(name.source), shown));
        }
      }
    }
  }
}

} // namespace

int translationCommandNamesTests() {
  return checks.run([] {
    CHECK_NAMES(kNames, "does");
    strayTests();
  });
}

MITCAD_UNIT_TEST(translationCommandNamesTests);
