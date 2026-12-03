// SPDX-License-Identifier: MIT
// The interface language (mitcad#1460): which language a start takes, and
// the catalogues the build made (cmake/Translations.cmake): Finnish names
// itself and translates the commands, the pseudo-language marks every text,
// and a text is found also where its context at run time is not lupdate's.
#include "UnitTests.hpp"
#include "framework/Language.hpp"

#include <cstdio>

#include <QDir>
#include <QFileInfo>
#include <QFontDatabase>
#include <QFontMetrics>
#include <QGuiApplication>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {
int failures = 0;
void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "language.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(expr) check((expr), #expr, __LINE__)

// Whether the interface font draws `glyphs` of a language's writing system
// (mitcad#2753): Qt finds a font of the writing system for the characters
// the interface font lacks, as the application does. A test's offscreen
// platform may have no font of that writing system at all (on Windows it
// reads the fonts of Qt's own lib/fonts, which Qt no longer ships, not the
// system's), and then there is nothing to check: said, not failed.
void checkGlyphs(QFontDatabase::WritingSystem system, const QString& glyphs, const char* language) {
  if (QFontDatabase::families(system).isEmpty()) {
    std::fprintf(stderr,
                 "language.cpp: note: the %s platform has no font for %s; its glyph check is left out\n",
                 QGuiApplication::platformName().toUtf8().constData(), language);
    return;
  }
  const QFontMetrics interfaceFont(QGuiApplication::font());
  for (const QChar glyph : glyphs) {
    if (!interfaceFont.inFont(glyph)) {
      std::fprintf(stderr, "language.cpp: the interface font draws no %s glyph U+%04X\n", language,
                   static_cast<unsigned int>(glyph.unicode()));
      ++failures;
    }
  }
}
} // namespace

int languageTests() {
  using mitcad::chooseLanguage;
  const QStringList available{QStringLiteral("fi")};
  const QStringList finnishSystem{QStringLiteral("fi-FI"), QStringLiteral("en-US")};
  const QStringList englishSystem{QStringLiteral("en-US")};

  // --language, then MITCAD_LANGUAGE, then the preference, then the system.
  auto choice = chooseLanguage(QStringLiteral("fi"), QStringLiteral("en"), QString(), englishSystem, available);
  CHECK(choice.code == QStringLiteral("fi") && choice.reason == QStringLiteral("--language"));
  choice = chooseLanguage(QStringLiteral("en"), QString(), QStringLiteral("fi"), finnishSystem, available);
  CHECK(choice.code == QStringLiteral("en") && choice.reason == QStringLiteral("--language"));
  choice = chooseLanguage(QString(), QStringLiteral("en"), QStringLiteral("fi"), finnishSystem, available);
  CHECK(choice.code == QStringLiteral("en") && choice.reason == QStringLiteral("MITCAD_LANGUAGE"));
  choice = chooseLanguage(QString(), QString(), QStringLiteral("fi"), englishSystem, available);
  CHECK(choice.code == QStringLiteral("fi") && choice.reason == QStringLiteral("preference"));
  choice = chooseLanguage(QString(), QString(), QStringLiteral("en"), finnishSystem, available);
  CHECK(choice.code == QStringLiteral("en") && choice.reason == QStringLiteral("preference"));
  // Automatic: Finnish only when it is the system's first language.
  choice = chooseLanguage(QString(), QString(), QString(), finnishSystem, available);
  CHECK(choice.code == QStringLiteral("fi") && choice.reason.startsWith(QStringLiteral("automatic: ")));
  choice = chooseLanguage(QString(), QString(), QStringLiteral("auto"), englishSystem, available);
  CHECK(choice.code == QStringLiteral("en") && choice.reason.contains(QStringLiteral("en-US")));
  choice = chooseLanguage(QString(), QString(), QString(),
                          {QStringLiteral("sv-SE"), QStringLiteral("fi-FI")}, available);
  CHECK(choice.code == QStringLiteral("en"));
  choice = chooseLanguage(QString(), QString(), QString(), {}, available);
  CHECK(choice.code == QStringLiteral("en"));
  // A region is matched to its language; a language without a catalogue
  // is English, and says so.
  choice = chooseLanguage(QStringLiteral("fi_FI"), QString(), QString(), englishSystem, available);
  CHECK(choice.code == QStringLiteral("fi"));
  choice = chooseLanguage(QStringLiteral("de"), QString(), QString(), finnishSystem, available);
  CHECK(choice.code == QStringLiteral("en") && choice.reason.contains(QStringLiteral("no catalogue for de")));
  choice = chooseLanguage(QString(), QString(), QStringLiteral("de"), finnishSystem, available);
  CHECK(choice.code == QStringLiteral("fi") && choice.reason.contains(QStringLiteral("no catalogue for the preference de")));
  // A language with its region in its code (mitcad#2650, zh_CN): the system
  // names it with a script ("zh-Hans-CN" on macOS, "zh-Hans"), with a dash
  // or in small letters; Traditional Chinese is not Simplified Chinese.
  {
    const QStringList withChinese{QStringLiteral("fi"), QStringLiteral("zh_CN")};
    for (const char* tag : {"zh-CN", "zh_CN", "zh-Hans-CN", "zh-Hans", "zh_Hans_CN", "zh-Hans-HK"}) {
      choice = chooseLanguage(QString(), QString(), QString(), {QString::fromLatin1(tag), QStringLiteral("en-US")},
                              withChinese);
      if (choice.code != QStringLiteral("zh_CN")) {
        std::fprintf(stderr, "language.cpp: the system's %s chose %s\n", tag, choice.code.toUtf8().constData());
        ++failures;
      }
    }
    for (const char* tag : {"zh-TW", "zh-Hant-TW", "zh-Hant", "zh-Hant-CN"}) {
      choice = chooseLanguage(QString(), QString(), QString(), {QString::fromLatin1(tag)}, withChinese);
      CHECK(choice.code == QStringLiteral("en"));
    }
    choice = chooseLanguage(QStringLiteral("zh_cn"), QString(), QString(), englishSystem, withChinese);
    CHECK(choice.code == QStringLiteral("zh_CN") && choice.reason == QStringLiteral("--language"));
    choice = chooseLanguage(QString(), QStringLiteral("zh-CN"), QString(), englishSystem, withChinese);
    CHECK(choice.code == QStringLiteral("zh_CN"));
    choice = chooseLanguage(QString(), QString(), QStringLiteral("zh_CN"), finnishSystem, withChinese);
    CHECK(choice.code == QStringLiteral("zh_CN") && choice.reason == QStringLiteral("preference"));
    choice = chooseLanguage(QString(), QString(), QString(), finnishSystem, withChinese);
    CHECK(choice.code == QStringLiteral("fi"));
  }

  const QStringList withJapanese{QStringLiteral("fi"), QStringLiteral("ja")};
  choice = chooseLanguage({}, {}, {}, {QStringLiteral("ja-JP")}, withJapanese);
  CHECK(choice.code == QStringLiteral("ja"));

  checkGlyphs(QFontDatabase::Japanese, QStringLiteral("日本語ひらがなカタカナ"), "Japanese");
  checkGlyphs(QFontDatabase::SimplifiedChinese, QStringLiteral("简体中文拉伸草图俯视图"), "Simplified Chinese");

  // A status line composed of the catalogue's own texts is in the
  // interface language already, not a model message left English
  // (mitcad#2753): a command's name and its prompt in small letters, a
  // hint with its key filled in, a prompt and a hint as two sentences.
  {
    const QSet<QString> shown{QStringLiteral("Deixar pender"), QStringLiteral("Junta"),
                              QStringLiteral("Remova um item selecionado clicando nele; ✕ limpa esta entrada.")};
    const QStringList patterns{QStringLiteral("Selecione %1."),
                               QStringLiteral("Crie um esboço para começar a modelar. %1 encontra comandos."),
                               QStringLiteral("%1: %2"), QStringLiteral("%1 mm")};
    CHECK(mitcad::composedOfTexts(QStringLiteral("Selecione item."), shown, patterns));
    CHECK(mitcad::composedOfTexts(QStringLiteral("Deixar pender: selecione item."), shown, patterns));
    CHECK(mitcad::composedOfTexts(
        QStringLiteral("Crie um esboço para começar a modelar. S encontra comandos."), shown, patterns));
    CHECK(mitcad::composedOfTexts(
        QStringLiteral("Junta: selecione origem a. Remova um item selecionado clicando nele; ✕ limpa esta entrada."),
        shown, patterns));
    CHECK(mitcad::composedOfTexts(QStringLiteral("Deixar pender\nSelecione item."), shown, patterns));
    // English is not: a part left English, or only a pattern without words
    // of its own ("%1: %2", "%1 mm"), which nearly any text would match.
    CHECK(!mitcad::composedOfTexts(QStringLiteral("Deixar pender: select item."), shown, patterns));
    CHECK(!mitcad::composedOfTexts(QStringLiteral("The sketch is not closed: 3 mm"), shown, patterns));
    CHECK(!mitcad::composedOfTexts(QStringLiteral("12 mm"), shown, patterns));
    CHECK(!mitcad::composedOfTexts(QString(), shown, patterns));
    CHECK(!mitcad::composedOfTexts(QStringLiteral("Junta: select origin a. Remove a picked item by clicking it."),
                                   shown, patterns));
  }

  // A regional language (mitcad#2652): pt_BR by its code in either spelling
  // and by the system's tag pt-BR; another region of Portuguese has no
  // catalogue of its own and is English.
  const QStringList withPortuguese{QStringLiteral("fi"), QStringLiteral("pt_BR")};
  choice = chooseLanguage(QStringLiteral("pt_BR"), QString(), QString(), englishSystem, withPortuguese);
  CHECK(choice.code == QStringLiteral("pt_BR") && choice.reason == QStringLiteral("--language"));
  choice = chooseLanguage(QStringLiteral("pt-BR"), QString(), QString(), englishSystem, withPortuguese);
  CHECK(choice.code == QStringLiteral("pt_BR"));
  choice = chooseLanguage(QString(), QString(), QString(), {QStringLiteral("pt-BR"), QStringLiteral("en-US")},
                          withPortuguese);
  CHECK(choice.code == QStringLiteral("pt_BR") && choice.reason.startsWith(QStringLiteral("automatic: ")));
  choice = chooseLanguage(QString(), QString(), QString(), {QStringLiteral("pt-PT")}, withPortuguese);
  CHECK(choice.code == QStringLiteral("en"));

#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  // The catalogues the build made.
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  const QString finnish = folder.filePath(QStringLiteral("mitcad_fi.qm"));
  CHECK(QFileInfo::exists(finnish));
  CHECK(mitcad::catalogueText(finnish, "LanguageName", "English") == QStringLiteral("Suomi"));
  CHECK(mitcad::catalogueText(finnish, "QObject", "Extrude") == QStringLiteral("Pursotus"));
  // The context-free part: a context lupdate did not see.
  CHECK(mitcad::catalogueText(finnish, "NoSuchContext", "Extrude") == QStringLiteral("Pursotus"));
  CHECK(mitcad::catalogueText(finnish, "QObject", "No such text in MitCad").isEmpty());
  // Italian (mitcad#2656): names itself and translates the commands.
  const QString italian = folder.filePath(QStringLiteral("mitcad_it.qm"));
  CHECK(QFileInfo::exists(italian));
  CHECK(mitcad::catalogueText(italian, "LanguageName", "English") == QStringLiteral("Italiano"));
  CHECK(mitcad::catalogueText(italian, "QObject", "Extrude") == QStringLiteral("Estrusione"));

  // Brazilian Portuguese (mitcad#2652): names itself and translates the
  // commands.
  const QString portuguese = folder.filePath(QStringLiteral("mitcad_pt_BR.qm"));
  CHECK(QFileInfo::exists(portuguese));
  CHECK(mitcad::catalogueText(portuguese, "LanguageName", "English") == QStringLiteral("Português (Brasil)"));
  CHECK(mitcad::catalogueText(portuguese, "QObject", "Extrude") == QStringLiteral("Extrusão"));

  // Spanish (mitcad#2654): names itself and translates the commands.
  const QString spanish = folder.filePath(QStringLiteral("mitcad_es.qm"));
  CHECK(QFileInfo::exists(spanish));
  CHECK(mitcad::catalogueText(spanish, "LanguageName", "English") == QStringLiteral("Español"));
  CHECK(mitcad::catalogueText(spanish, "QObject", "Extrude") == QStringLiteral("Extrusión"));

  // German (mitcad#2653): names itself and translates the commands.
  const QString german = folder.filePath(QStringLiteral("mitcad_de.qm"));
  CHECK(QFileInfo::exists(german));
  CHECK(mitcad::catalogueText(german, "LanguageName", "English") == QStringLiteral("Deutsch"));
  CHECK(mitcad::catalogueText(german, "QObject", "Extrude") == QStringLiteral("Extrusion"));
  // The files that translate outside a Q_OBJECT class have their texts in
  // the context they look them up in, not only in the context-free part
  // (mitcad#1472): a plain translator finds them.
  {
    QTranslator plain;
    CHECK(plain.load(finnish));
    const char* const own[][2] = {
        {"DrawingTools", "Hole Table"},     {"ProjectDialogs", "Project Folder"},
        {"BindingList", "Appearance"},      {"ProjectSettings", "never"},
        {"UpdateController", "It is a pre-release."},
        {"ProjectBrowser", "Editing"},      {"IamImport", "%1 parametric"},
        {"CloudAddress", "Shared folder"},  {"ProjectPicker", "Local project"},
        {"LiveDialogs", "Live Updates"},    {"ProjectsPanel", "Not recorded"},
        {"ParameterSuggest", "An angle"},
        // The standard views' commands as whole texts (mitcad#1687) and the
        // orientation cube's faces (mitcad#1674).
        {"View", "Top View"},               {"View", "Looks at the design from the top"},
        {"View", "Isometric View"},         {"ViewCube", "TOP"},
        {"ViewCube", "FRONT"}};
    for (const auto& message : own) {
      if (plain.translate(message[0], message[1]).isEmpty()) {
        std::fprintf(stderr, "language.cpp: no translation of '%s' in the context %s\n", message[1], message[0]);
        ++failures;
      }
    }
    // Not a view's name put into "%1 View" (mitcad#1687: a hyphenated
    // compound in Finnish).
    CHECK(plain.translate("mitcad::ViewController", "%1 View").isEmpty());
    CHECK(!plain.translate("View", "Top View").contains(QLatin1Char('-')));
  }
  // French (mitcad#2651): its own name, as Preferences lists it, and its
  // texts in their contexts and in the context-free part.
  {
    const QString french = folder.filePath(QStringLiteral("mitcad_fr.qm"));
    CHECK(QFileInfo::exists(french));
    CHECK(mitcad::catalogueText(french, "LanguageName", "English") == QStringLiteral("Français"));
    CHECK(mitcad::catalogueText(french, "QObject", "Extrude") == QStringLiteral("Extrusion"));
    CHECK(mitcad::catalogueText(french, "NoSuchContext", "Extrude") == QStringLiteral("Extrusion"));
    CHECK(mitcad::catalogueText(french, "RibbonName", "Sketch") == QStringLiteral("Esquisse"));
  }
  // Polish (mitcad#3005): its own name, as Preferences lists it, its texts
  // in their contexts and in the context-free part, and Qt's three plural
  // forms (1; 2-4, 22-24; 5-21 and the rest).
  {
    const QString polish = folder.filePath(QStringLiteral("mitcad_pl.qm"));
    CHECK(QFileInfo::exists(polish));
    CHECK(mitcad::catalogueText(polish, "LanguageName", "English") == QStringLiteral("Polski"));
    CHECK(mitcad::catalogueText(polish, "QObject", "Extrude") == QStringLiteral("Wyciągnięcie"));
    CHECK(mitcad::catalogueText(polish, "NoSuchContext", "Extrude") == QStringLiteral("Wyciągnięcie"));
    CHECK(mitcad::catalogueText(polish, "RibbonName", "Sketch") == QStringLiteral("Szkic"));
    QTranslator plural;
    CHECK(plural.load(polish));
    CHECK(plural.translate("Choice", "Profile Plane") == QStringLiteral("Płaszczyzna profilu"));
    CHECK(plural.translate("mitcad::BrowserPanel", "%n annotation(s)", nullptr, 1) ==
          QStringLiteral("%n adnotacja"));
    for (const int count : {2, 4, 22}) {
      CHECK(plural.translate("mitcad::BrowserPanel", "%n annotation(s)", nullptr, count) ==
            QStringLiteral("%n adnotacje"));
    }
    for (const int count : {5, 12, 17, 25}) {
      CHECK(plural.translate("mitcad::BrowserPanel", "%n annotation(s)", nullptr, count) ==
            QStringLiteral("%n adnotacji"));
    }
    // A model message's plural template (mitcad#3005): the form for its
    // count.
    const char* lost = "%n constraints lost their geometry with the edit of the block";
    CHECK(plural.translate("ModelMessage", lost, nullptr, 3) ==
          QStringLiteral("%n wiązania utraciły geometrię podczas edycji bloku"));
    CHECK(plural.translate("ModelMessage", lost, nullptr, 7) ==
          QStringLiteral("%n wiązań utraciło geometrię podczas edycji bloku"));
  }
  // English's plural forms (mitcad#1756): a count says "1 degree of
  // freedom" and "17 degrees of freedom", never "degree(s)"; the other
  // texts are not in it (English already).
  {
    const QString english = folder.filePath(QStringLiteral("mitcad_en.qm"));
    CHECK(QFileInfo::exists(english));
    QTranslator plurals;
    CHECK(plurals.load(english));
    CHECK(plurals.translate("mitcad::sketch::SketchOverlay", "%1: %n degree(s) of freedom", nullptr, 1) ==
          QStringLiteral("%1: %n degree of freedom"));
    CHECK(plurals.translate("mitcad::sketch::SketchOverlay", "%1: %n degree(s) of freedom", nullptr, 17) ==
          QStringLiteral("%1: %n degrees of freedom"));
    CHECK(plurals.translate("mitcad::BrowserPanel", "%n annotation(s)", nullptr, 1) ==
          QStringLiteral("%n annotation"));
    CHECK(plurals.translate("mitcad::BrowserPanel", "%n annotation(s)", nullptr, 2) ==
          QStringLiteral("%n annotations"));
    CHECK(plurals.translate("mitcad::AppearanceDialog", "Used by %n body(ies)", nullptr, 3) ==
          QStringLiteral("Used by %n bodies"));
    // The Render workspace's check (mitcad#2013): its pronouns agree too.
    const char* hidden =
        "%n hidden body(ies) will not be in the image. Show them in the Browser if they belong in it.";
    CHECK(plurals.translate("RenderReadyCheck", hidden, nullptr, 1) ==
          QStringLiteral("%n hidden body will not be in the image. Show it in the Browser if it belongs in it."));
    CHECK(plurals.translate("RenderReadyCheck", hidden, nullptr, 2) ==
          QStringLiteral("%n hidden bodies will not be in the image. Show them in the Browser if they belong in it."));
    CHECK(plurals.translate("QObject", "Extrude").isEmpty());
    // Not a language to choose: English is listed once, as itself.
    int englishes = 0;
    for (const mitcad::InterfaceLanguage& language : mitcad::availableLanguages()) {
      englishes += language.code == QStringLiteral("en") ? 1 : 0;
    }
    CHECK(englishes == 1);
  }
  const QString pseudo = folder.filePath(QStringLiteral("mitcad_xx.qm"));
  CHECK(QFileInfo::exists(pseudo));
  const QString marked = mitcad::catalogueText(pseudo, "QObject", "Extrude");
  CHECK(marked.startsWith(QLatin1Char('[')) && marked.endsWith(QLatin1Char(']')) && marked.size() > 9);
  CHECK(mitcad::catalogueText(pseudo, "LanguageName", "English").startsWith(QLatin1Char('[')));
  // Japanese (mitcad#2655): names itself and uses the same plural form for every count.
  {
    const QString japanese = folder.filePath(QStringLiteral("mitcad_ja.qm"));
    CHECK(QFileInfo::exists(japanese));
    CHECK(mitcad::catalogueText(japanese, "LanguageName", "English") == QStringLiteral("日本語"));
    CHECK(mitcad::catalogueText(japanese, "QObject", "Extrude") == QStringLiteral("押し出し"));
    QTranslator plain;
    CHECK(plain.load(japanese));
    CHECK(plain.translate("Choice", "Profile Plane") == QStringLiteral("プロファイル平面"));
    CHECK(plain.translate("mitcad::AutoselectPanel", "Drawings") == QStringLiteral("作図のみ"));
    CHECK(plain.translate("mitcad::ParametersDialog", "Strict") == QStringLiteral("厳格"));
    CHECK(plain.translate("mitcad::ViewController", "&Language:") == QStringLiteral("言語(&L):"));
    for (const int count : {1, 2, 17}) {
      CHECK(plain.translate("mitcad::BrowserPanel", "%n annotation(s)", nullptr, count) ==
            QStringLiteral("%n件の注釈"));
    }
  }
  // Simplified Chinese (mitcad#2650): its own name, as Preferences lists it,
  // its texts in their contexts and in the context-free part, an
  // accelerator after the text, and one plural form that keeps the count.
  {
    const QString chinese = folder.filePath(QStringLiteral("mitcad_zh_CN.qm"));
    CHECK(QFileInfo::exists(chinese));
    CHECK(mitcad::catalogueText(chinese, "LanguageName", "English") == QStringLiteral("简体中文"));
    CHECK(mitcad::catalogueText(chinese, "QObject", "Extrude") == QStringLiteral("拉伸"));
    CHECK(mitcad::catalogueText(chinese, "NoSuchContext", "Extrude") == QStringLiteral("拉伸"));
    CHECK(mitcad::catalogueText(chinese, "RibbonName", "Sketch") == QStringLiteral("草图"));
    QTranslator plain;
    CHECK(plain.load(chinese));
    CHECK(plain.translate("View", "Top View") == QStringLiteral("俯视图"));
    CHECK(plain.translate("ViewCube", "FRONT") == QStringLiteral("前"));
    CHECK(plain.translate("Choice", "Nylon") == QStringLiteral("尼龙"));
    CHECK(plain.translate("QObject", "Web") == QStringLiteral("腹板"));
    CHECK(plain.translate("QObject", "Web", "Cell Grid: the wall between neighboring cells") ==
          QStringLiteral("隔壁厚度"));
    for (const int count : {1, 2, 17}) {
      const QString annotations = plain.translate("mitcad::BrowserPanel", "%n annotation(s)", nullptr, count);
      CHECK(annotations.contains(QStringLiteral("%n")) && !annotations.contains(QStringLiteral("annotation")));
    }
  }
#endif
  return failures;
}
MITCAD_UNIT_TEST(languageTests);
