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

  // The two Portuguese variants each match their own system and explicit locale.
  {
    const QStringList portuguese{QStringLiteral("pt_BR"), QStringLiteral("pt_PT")};
    CHECK(chooseLanguage({}, {}, {}, {QStringLiteral("pt-PT")}, portuguese).code == QStringLiteral("pt_PT"));
    CHECK(chooseLanguage({}, {}, {}, {QStringLiteral("pt-BR")}, portuguese).code == QStringLiteral("pt_BR"));
    CHECK(chooseLanguage(QStringLiteral("pt-pt"), {}, {}, englishSystem, portuguese).code == QStringLiteral("pt_PT"));
    CHECK(chooseLanguage(QStringLiteral("pt-br"), {}, {}, englishSystem, portuguese).code == QStringLiteral("pt_BR"));
  }

  const QStringList withJapanese{QStringLiteral("fi"), QStringLiteral("ja")};
  choice = chooseLanguage({}, {}, {}, {QStringLiteral("ja-JP")}, withJapanese);
  CHECK(choice.code == QStringLiteral("ja"));

  const QStringList withCzech{QStringLiteral("fi"), QStringLiteral("cs")};
  choice = chooseLanguage(QStringLiteral("cs_CZ"), {}, {}, englishSystem, withCzech);
  CHECK(choice.code == QStringLiteral("cs") && choice.reason == QStringLiteral("--language"));
  choice = chooseLanguage({}, {}, {}, {QStringLiteral("cs-CZ")}, withCzech);
  CHECK(choice.code == QStringLiteral("cs") && choice.reason.startsWith(QStringLiteral("automatic: ")));

  const QStringList withKorean{QStringLiteral("fi"), QStringLiteral("ko")};
  choice = chooseLanguage({}, {}, {}, {QStringLiteral("ko-KR")}, withKorean);
  CHECK(choice.code == QStringLiteral("ko") && choice.reason.startsWith(QStringLiteral("automatic: ")));
  choice = chooseLanguage(QStringLiteral("ko_KR"), {}, {}, englishSystem, withKorean);
  CHECK(choice.code == QStringLiteral("ko") && choice.reason == QStringLiteral("--language"));

  const QStringList withDutch{QStringLiteral("fi"), QStringLiteral("nl")};
  for (const char* locale : {"nl-NL", "nl-BE"}) {
    const QString tag = QString::fromLatin1(locale);
    choice = chooseLanguage({}, {}, {}, {tag}, withDutch);
    CHECK(choice.code == QStringLiteral("nl") && choice.reason.startsWith(QStringLiteral("automatic: ")));
    choice = chooseLanguage(tag, {}, {}, englishSystem, withDutch);
    CHECK(choice.code == QStringLiteral("nl") && choice.reason == QStringLiteral("--language"));
  }

  const QStringList withSwedish{QStringLiteral("fi"), QStringLiteral("sv")};
  for (const char* locale : {"sv-SE", "sv-FI"}) {
    const QString tag = QString::fromLatin1(locale);
    choice = chooseLanguage({}, {}, {}, {tag}, withSwedish);
    CHECK(choice.code == QStringLiteral("sv") && choice.reason.startsWith(QStringLiteral("automatic: ")));
    choice = chooseLanguage(tag, {}, {}, englishSystem, withSwedish);
    CHECK(choice.code == QStringLiteral("sv") && choice.reason == QStringLiteral("--language"));
  }

  const QStringList withDanish{QStringLiteral("fi"), QStringLiteral("da")};
  const QString danishTag = QStringLiteral("da-DK");
  choice = chooseLanguage({}, {}, {}, {danishTag}, withDanish);
  CHECK(choice.code == QStringLiteral("da") && choice.reason.startsWith(QStringLiteral("automatic: ")));
  choice = chooseLanguage(danishTag, {}, {}, englishSystem, withDanish);
  CHECK(choice.code == QStringLiteral("da") && choice.reason == QStringLiteral("--language"));

  const QStringList withEstonian{QStringLiteral("fi"), QStringLiteral("et")};
  const QString estonianTag = QStringLiteral("et-EE");
  choice = chooseLanguage({}, {}, {}, {estonianTag}, withEstonian);
  CHECK(choice.code == QStringLiteral("et") && choice.reason.startsWith(QStringLiteral("automatic: ")));
  choice = chooseLanguage(estonianTag, {}, {}, englishSystem, withEstonian);
  CHECK(choice.code == QStringLiteral("et") && choice.reason == QStringLiteral("--language"));

  const QStringList withTurkish{QStringLiteral("fi"), QStringLiteral("tr")};
  const QString turkishTag = QStringLiteral("tr-TR");
  const QStringList turkishSystem{turkishTag, QStringLiteral("en-GB")};
  choice = chooseLanguage({}, {}, {}, turkishSystem, withTurkish);
  CHECK(choice.code == QStringLiteral("tr") && choice.reason.startsWith(QStringLiteral("automatic: ")));
  choice = chooseLanguage({}, {}, QStringLiteral("tr"), englishSystem, withTurkish);
  CHECK(choice.code == QStringLiteral("tr") && choice.reason == QStringLiteral("preference"));

  const QStringList withVietnamese{QStringLiteral("fi"), QStringLiteral("vi")};
  const QString vietnameseTag = QStringLiteral("vi-VN");
  choice = chooseLanguage({}, {}, {}, {vietnameseTag, QStringLiteral("en-US")}, withVietnamese);
  CHECK(choice.code == QStringLiteral("vi") && choice.reason.startsWith(QStringLiteral("automatic: ")));
  choice = chooseLanguage(QStringLiteral("vi"), {}, {}, englishSystem, withVietnamese);
  CHECK(choice.code == QStringLiteral("vi") && choice.reason == QStringLiteral("--language"));
  choice = chooseLanguage({}, QStringLiteral("vi"), {}, englishSystem, withVietnamese);
  CHECK(choice.code == QStringLiteral("vi") && choice.reason == QStringLiteral("MITCAD_LANGUAGE"));
  choice = chooseLanguage({}, {}, QStringLiteral("vi"), englishSystem, withVietnamese);
  CHECK(choice.code == QStringLiteral("vi") && choice.reason == QStringLiteral("preference"));

  const QStringList regionalLanguages{QStringLiteral("bg"), QStringLiteral("el"), QStringLiteral("hr"),
                                      QStringLiteral("hu"), QStringLiteral("ro")};
  for (const char* locale : {"bg-BG", "el-GR", "hr-HR", "hu-HU", "ro-RO"}) {
    const QString tag = QString::fromLatin1(locale);
    choice = chooseLanguage({}, {}, {}, {tag}, regionalLanguages);
    CHECK(choice.code == tag.left(2) && choice.reason.startsWith(QStringLiteral("automatic: ")));
  }

  const QStringList withIrish{QStringLiteral("fi"), QStringLiteral("ga")};
  choice = chooseLanguage(QStringLiteral("ga_IE"), {}, {}, englishSystem, withIrish);
  CHECK(choice.code == QStringLiteral("ga") && choice.reason == QStringLiteral("--language"));
  choice = chooseLanguage({}, {}, {}, {QStringLiteral("ga-IE")}, withIrish);
  CHECK(choice.code == QStringLiteral("ga") && choice.reason.startsWith(QStringLiteral("automatic: ")));

  const QStringList withLatvian{QStringLiteral("fi"), QStringLiteral("lv")};
  choice = chooseLanguage(QStringLiteral("lv_LV"), {}, {}, englishSystem, withLatvian);
  CHECK(choice.code == QStringLiteral("lv") && choice.reason == QStringLiteral("--language"));
  choice = chooseLanguage({}, {}, {}, {QStringLiteral("lv-LV")}, withLatvian);
  CHECK(choice.code == QStringLiteral("lv") && choice.reason.startsWith(QStringLiteral("automatic: ")));

  const QStringList withMaltese{QStringLiteral("fi"), QStringLiteral("mt")};
  choice = chooseLanguage(QStringLiteral("mt_MT"), {}, {}, englishSystem, withMaltese);
  CHECK(choice.code == QStringLiteral("mt") && choice.reason == QStringLiteral("--language"));
  choice = chooseLanguage({}, {}, {}, {QStringLiteral("mt-MT")}, withMaltese);
  CHECK(choice.code == QStringLiteral("mt") && choice.reason.startsWith(QStringLiteral("automatic: ")));

  const QStringList withLithuanian{QStringLiteral("fi"), QStringLiteral("lt")};
  choice = chooseLanguage(QStringLiteral("lt_LT"), {}, {}, englishSystem, withLithuanian);
  CHECK(choice.code == QStringLiteral("lt") && choice.reason == QStringLiteral("--language"));
  choice = chooseLanguage({}, {}, {}, {QStringLiteral("lt-LT")}, withLithuanian);
  CHECK(choice.code == QStringLiteral("lt") && choice.reason.startsWith(QStringLiteral("automatic: ")));

  const QStringList withSlovak{QStringLiteral("fi"), QStringLiteral("sk")};
  choice = chooseLanguage(QStringLiteral("sk_SK"), {}, {}, englishSystem, withSlovak);
  CHECK(choice.code == QStringLiteral("sk") && choice.reason == QStringLiteral("--language"));
  choice = chooseLanguage({}, {}, {}, {QStringLiteral("sk-SK")}, withSlovak);
  CHECK(choice.code == QStringLiteral("sk") && choice.reason.startsWith(QStringLiteral("automatic: ")));

  const QStringList withSlovenian{QStringLiteral("fi"), QStringLiteral("sl")};
  choice = chooseLanguage(QStringLiteral("sl_SI"), {}, {}, englishSystem, withSlovenian);
  CHECK(choice.code == QStringLiteral("sl") && choice.reason == QStringLiteral("--language"));
  choice = chooseLanguage({}, {}, {}, {QStringLiteral("sl-SI")}, withSlovenian);
  CHECK(choice.code == QStringLiteral("sl") && choice.reason.startsWith(QStringLiteral("automatic: ")));

  checkGlyphs(QFontDatabase::Japanese, QStringLiteral("日本語ひらがなカタカナ"), "Japanese");
  checkGlyphs(QFontDatabase::SimplifiedChinese, QStringLiteral("简体中文拉伸草图俯视图"), "Simplified Chinese");
  checkGlyphs(QFontDatabase::Korean, QStringLiteral("한국어스케치도면"), "Korean");
  checkGlyphs(QFontDatabase::Cyrillic, QStringLiteral("БългарскиЧертежЩъ"), "Bulgarian");
  checkGlyphs(QFontDatabase::Vietnamese, QStringLiteral("TiếngViệtĐùnđặctrưngữộẫẳỗỡ"), "Vietnamese");
  checkGlyphs(QFontDatabase::Greek, QStringLiteral("ΕλληνικάΣχέδιοΌψη"), "Greek");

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
  // Hungarian (mitcad#3299): its own name, exact contexts and one plural form for every count.
  {
    const QString hungarian = folder.filePath(QStringLiteral("mitcad_hu.qm"));
    CHECK(QFileInfo::exists(hungarian));
    QTranslator plain;
    CHECK(plain.load(hungarian));
    CHECK(plain.translate("LanguageName", "English") == QStringLiteral("Magyar"));
    CHECK(plain.translate("QObject", "Extrude") == QStringLiteral("Kihúzás"));
    CHECK(plain.translate("RibbonName", "Sketch") == QStringLiteral("Vázlat"));
    CHECK(plain.translate("Choice", "Profile Plane") == QStringLiteral("Profilsík"));
    CHECK(plain.translate("QFileDialog", "Files of &type:") == QStringLiteral("Fájl&típus:"));
    CHECK(plain.translate("NoSuchContext", "Extrude").isEmpty());
    CHECK(mitcad::catalogueText(hungarian, "NoSuchContext", "Extrude") == QStringLiteral("Kihúzás"));
    for (const int count : {0, 1, 2, 17}) {
      CHECK(plain.translate("mitcad::BrowserPanel", "%n annotation(s)", nullptr, count) ==
            QStringLiteral("%n jegyzet"));
    }
  }
  // Czech (mitcad#3805): its name and Qt's forms for 1, 2–4, and other counts.
  {
    const QString czech = folder.filePath(QStringLiteral("mitcad_cs.qm"));
    CHECK(QFileInfo::exists(czech));
    CHECK(mitcad::catalogueText(czech, "LanguageName", "English") == QStringLiteral("Čeština"));
    QTranslator plural;
    CHECK(plural.load(czech));
    CHECK(plural.translate("mitcad::BrowserPanel", "%n annotation(s)", nullptr, 1) ==
          QStringLiteral("%n poznámka"));
    for (const int count : {2, 4}) {
      CHECK(plural.translate("mitcad::BrowserPanel", "%n annotation(s)", nullptr, count) ==
            QStringLiteral("%n poznámky"));
    }
    for (const int count : {0, 5, 22}) {
      CHECK(plural.translate("mitcad::BrowserPanel", "%n annotation(s)", nullptr, count) ==
            QStringLiteral("%n poznámek"));
    }
  }
  // European Portuguese: the displayed language name and representative Qt plural forms.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_pt_PT.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Português (Portugal)"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    CHECK(catalogue.translate("mitcad::DocumentFrame", "Close Tab") == QStringLiteral("Fechar separador"));
    const char* text = "%n annotation(s)";
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 1) ==
          QStringLiteral("%n anotação"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 0) ==
          QStringLiteral("%n anotações"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 2) ==
          QStringLiteral("%n anotações"));
    // The Qt catalogue must contain modern dialog keys even when the
    // package uses the supplement to Qt's legacy European Portuguese file.
    QTranslator qt;
    CHECK(qt.load(folder.filePath(QStringLiteral("qtbase_pt_PT.qm"))));
    CHECK(!qt.translate("QFileDialog", "File &name:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Look in:").isEmpty() ||
          !qt.translate("QFileDialog", "&Look in:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Files of type:").isEmpty() ||
          !qt.translate("QFileDialog", "Files of &type:").isEmpty());
    CHECK(qt.translate("QPlatformTheme", "Cancel") == QStringLiteral("Cancelar"));
    CHECK(qt.translate("CloseButton", "Close Tab") == QStringLiteral("Fechar separador"));
    CHECK(qt.translate("QLocalSocket", "%1: Invalid name") == QStringLiteral("%1: Nome inválido"));
    const QString save = qt.translate("QPlatformTheme", "Save");
    CHECK(!save.isEmpty() && save != QStringLiteral("Save"));
  }
  // Bulgarian: the displayed language name and representative Qt plural forms.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_bg.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Български"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n annotation(s)";
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 1) ==
          QStringLiteral("%n анотация"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 0) ==
          QStringLiteral("%n анотации"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 2) ==
          QStringLiteral("%n анотации"));
  }
  // Romanian: the displayed language name and representative Qt plural forms.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_ro.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Română"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n annotation(s)";
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 1) ==
          QStringLiteral("%n adnotare"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 0) ==
          QStringLiteral("%n adnotări"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 19) ==
          QStringLiteral("%n adnotări"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 20) ==
          QStringLiteral("%n de adnotări"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 21) ==
          QStringLiteral("%n de adnotări"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 101) ==
          QStringLiteral("%n adnotări"));
    // Qt's own catalogue takes precedence when available; the Romanian
    // supplement supplies these modern file dialog and button keys otherwise.
    QTranslator qt;
    CHECK(qt.load(folder.filePath(QStringLiteral("qtbase_ro.qm"))));
    CHECK(!qt.translate("QFileDialog", "File &name:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Look in:").isEmpty() ||
          !qt.translate("QFileDialog", "&Look in:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Files of type:").isEmpty() ||
          !qt.translate("QFileDialog", "Files of &type:").isEmpty());
    const QString cancel = qt.translate("QPlatformTheme", "Cancel");
    CHECK(!cancel.isEmpty() && cancel != QStringLiteral("Cancel"));
    const QString save = qt.translate("QPlatformTheme", "Save");
    CHECK(!save.isEmpty() && save != QStringLiteral("Save"));
  }
  // Croatian: the displayed language name and representative Qt plural forms.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_hr.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Hrvatski"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n annotation(s)";
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 1) ==
          QStringLiteral("%n napomena"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 2) ==
          QStringLiteral("%n napomene"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 5) ==
          QStringLiteral("%n napomena"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 11) ==
          QStringLiteral("%n napomena"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 21) ==
          QStringLiteral("%n napomena"));
  }
  // Greek: the displayed language name and representative Qt plural forms.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_el.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Ελληνικά"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n annotation(s)";
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 1) ==
          QStringLiteral("%n σημείωση"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 0) ==
          QStringLiteral("%n σημειώσεις"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 2) ==
          QStringLiteral("%n σημειώσεις"));
    // Greek supplies a Qt dialog catalogue when QtBase has none.
    QTranslator qt;
    CHECK(qt.load(folder.filePath(QStringLiteral("qtbase_el.qm"))));
    CHECK(!qt.translate("QFileDialog", "File &name:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Look in:").isEmpty() ||
          !qt.translate("QFileDialog", "&Look in:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Files of type:").isEmpty() ||
          !qt.translate("QFileDialog", "Files of &type:").isEmpty());
    CHECK(qt.translate("QPlatformTheme", "Cancel") == QStringLiteral("Ακύρωση"));
    const QString save = qt.translate("QPlatformTheme", "Save");
    CHECK(!save.isEmpty() && save != QStringLiteral("Save"));
  }
  // Dutch (mitcad#4056): the displayed language name and representative Qt plural forms.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_nl.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Nederlands"));
    CHECK(mitcad::catalogueText(file, "QObject", "Extrude") == QStringLiteral("Extruderen"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n annotation(s)";
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 1) == QStringLiteral("%n annotatie"));
    for (const int count : {0, 2, 17}) {
      CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, count) == QStringLiteral("%n annotaties"));
    }
  }
  // Irish (mitcad#4057): the displayed name, Qt's three forms and native file dialogs.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_ga.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Gaeilge"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n annotation(s)";
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 1) == QStringLiteral("%n anótáil"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 2) == QStringLiteral("%n anótáil san iomlán"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 0) == QStringLiteral("Anótálacha: %n"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 5) == QStringLiteral("Anótálacha: %n"));
    QTranslator qt;
    CHECK(qt.load(folder.filePath(QStringLiteral("qtbase_ga.qm"))));
    CHECK(!qt.translate("QFileDialog", "File &name:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Look in:").isEmpty() ||
          !qt.translate("QFileDialog", "&Look in:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Files of type:").isEmpty() ||
          !qt.translate("QFileDialog", "Files of &type:").isEmpty());
    CHECK(qt.translate("QPlatformTheme", "Cancel") == QStringLiteral("Cealaigh"));
    CHECK(qt.translate("QPlatformTheme", "Save") == QStringLiteral("Sábháil"));
  }
  // Latvian distinguishes zero from positive counts and treats 11 as plural.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_lv.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Latviešu"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n annotation(s)";
    for (const int count : {1, 21}) {
      CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, count) ==
            QStringLiteral("%n anotācija"));
    }
    for (const int count : {2, 10, 11}) {
      CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, count) ==
            QStringLiteral("%n anotācijas"));
    }
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 0) ==
          QStringLiteral("%n anotāciju"));
    QTranslator qt;
    CHECK(qt.load(folder.filePath(QStringLiteral("qtbase_lv.qm"))));
    CHECK(!qt.translate("QFileDialog", "File &name:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Look in:").isEmpty() ||
          !qt.translate("QFileDialog", "&Look in:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Files of type:").isEmpty() ||
          !qt.translate("QFileDialog", "Files of &type:").isEmpty());
    CHECK(qt.translate("QPlatformTheme", "Cancel") == QStringLiteral("Atcelt"));
  }
  // Maltese (mitcad#4060): the displayed name, Qt's four forms and native file dialogs.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_mt.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Malti"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n annotation(s)";
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 1) == QStringLiteral("%n annotazzjoni"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 2) == QStringLiteral("%n annotazzjonijiet"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 0) == QStringLiteral("%n annotazzjonijiet"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 5) == QStringLiteral("%n annotazzjonijiet"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 11) == QStringLiteral("Annotazzjonijiet: %n"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 20) == QStringLiteral("%n annotazzjoni b’kollox"));
    QTranslator qt;
    CHECK(qt.load(folder.filePath(QStringLiteral("qtbase_mt.qm"))));
    CHECK(!qt.translate("QFileDialog", "File &name:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Look in:").isEmpty() ||
          !qt.translate("QFileDialog", "&Look in:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Files of type:").isEmpty() ||
          !qt.translate("QFileDialog", "Files of &type:").isEmpty());
    CHECK(qt.translate("QPlatformTheme", "Cancel") == QStringLiteral("Ikkanċella"));
    CHECK(qt.translate("QPlatformTheme", "Save") == QStringLiteral("Issejvja"));
  }
  // Lithuanian uses the genitive plural with zero, tens and counts ending in 11–19.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_lt.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Lietuvių"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n annotation(s)";
    for (const int count : {1, 21}) {
      CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, count) ==
            QStringLiteral("%n anotacija"));
    }
    for (const int count : {2, 9, 22}) {
      CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, count) ==
            QStringLiteral("%n anotacijos"));
    }
    for (const int count : {0, 10, 11, 12, 19, 20}) {
      CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, count) ==
            QStringLiteral("%n anotacijų"));
    }
    QTranslator qt;
    CHECK(qt.load(folder.filePath(QStringLiteral("qtbase_lt.qm"))));
    CHECK(!qt.translate("QFileDialog", "File &name:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Look in:").isEmpty() ||
          !qt.translate("QFileDialog", "&Look in:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Files of type:").isEmpty() ||
          !qt.translate("QFileDialog", "Files of &type:").isEmpty());
    CHECK(qt.translate("QPlatformTheme", "Cancel") == QStringLiteral("Atšaukti"));
  }
  // Swedish (mitcad#4061): the displayed language name and representative Qt plural forms.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_sv.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Svenska"));
    CHECK(mitcad::catalogueText(file, "QObject", "Extrude") == QStringLiteral("Extrudera"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n annotation(s)";
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 1) == QStringLiteral("%n annotering"));
    for (const int count : {0, 2, 17}) {
      CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, count) == QStringLiteral("%n annoteringar"));
    }
  }
  // The orientation cube's faces (mitcad#4264, GitHub mitcad/Mitcad#1477):
  // the face words, in capitals, of the languages whose faces read as
  // 'return', stayed in English or were in mixed case, and in every
  // catalogue a translation in capitals (or a script without case) that is
  // not the English 'BACK' or 'TOP' unless the language uses that word.
  {
    const char* const sources[] = {"FRONT", "BACK", "LEFT", "RIGHT", "TOP", "BOTTOM"};
    const struct {
      const char* language;
      QStringList faces;
    } expected[] = {
        {"sv", {QStringLiteral("FRAM"), QStringLiteral("BAK"), QStringLiteral("V\u00c4NSTER"),
                QStringLiteral("H\u00d6GER"), QStringLiteral("\u00d6VER"), QStringLiteral("UNDER")}},
        {"da", {QStringLiteral("FOR"), QStringLiteral("BAG"), QStringLiteral("VENSTRE"), QStringLiteral("HØJRE"),
                QStringLiteral("TOP"), QStringLiteral("BUND")}},
        {"et", {QStringLiteral("EES"), QStringLiteral("TAGA"), QStringLiteral("VASAK"), QStringLiteral("PAREM"),
                QStringLiteral("ÜLAL"), QStringLiteral("ALL")}},
        {"ga", {QStringLiteral("TOSACH"), QStringLiteral("CÚL"), QStringLiteral("CLÉ"), QStringLiteral("DEIS"),
                QStringLiteral("BARR"), QStringLiteral("BUN")}},
        {"lt", {QStringLiteral("PRIEKIS"), QStringLiteral("GALAS"), QStringLiteral("KAIRĖ"), QStringLiteral("DEŠINĖ"),
                QStringLiteral("VIRŠUS"), QStringLiteral("APAČIA")}},
        {"lv", {QStringLiteral("PRIEKŠA"), QStringLiteral("AIZMUGURE"), QStringLiteral("KREISĀ"),
                QStringLiteral("LABĀ"), QStringLiteral("AUGŠA"), QStringLiteral("APAKŠA")}},
        {"mt", {QStringLiteral("QUDDIEM"), QStringLiteral("WARA"), QStringLiteral("XELLUG"), QStringLiteral("LEMIN"),
                QStringLiteral("FUQ"), QStringLiteral("ISFEL")}},
        {"nl", {QStringLiteral("VOOR"), QStringLiteral("ACHTER"), QStringLiteral("LINKS"), QStringLiteral("RECHTS"),
                QStringLiteral("BOVEN"), QStringLiteral("ONDER")}},
        {"sk", {QStringLiteral("PREDNÁ"), QStringLiteral("ZADNÁ"), QStringLiteral("ĽAVÁ"), QStringLiteral("PRAVÁ"),
                QStringLiteral("HORNÁ"), QStringLiteral("DOLNÁ")}},
        {"sl", {QStringLiteral("SPREDAJ"), QStringLiteral("ZADAJ"), QStringLiteral("LEVO"), QStringLiteral("DESNO"),
                QStringLiteral("ZGORAJ"), QStringLiteral("SPODAJ")}},
    };
    for (const auto& language : expected) {
      QTranslator catalogue;
      CHECK(catalogue.load(folder.filePath(QStringLiteral("mitcad_%1.qm").arg(QLatin1String(language.language)))));
      for (int i = 0; i < 6; ++i) {
        const QString shown = catalogue.translate("ViewCube", sources[i]);
        if (shown != language.faces.at(i)) {
          std::fprintf(stderr, "language.cpp: the %s face %s is '%s', not '%s'\n", language.language, sources[i],
                       qPrintable(shown), qPrintable(language.faces.at(i)));
          ++failures;
        }
      }
    }
    const QStringList files = folder.entryList({QStringLiteral("mitcad_*.qm")}, QDir::Files);
    CHECK(files.size() > 1);
    for (const QString& name : files) {
      if (name == QStringLiteral("mitcad_en.qm")) {
        continue; // English's plural forms only
      }
      QTranslator catalogue;
      CHECK(catalogue.load(folder.filePath(name)));
      for (const char* source : sources) {
        const QString shown = catalogue.translate("ViewCube", source);
        // Danish says TOP too.
        const bool danishTop = name == QStringLiteral("mitcad_da.qm") && QLatin1String(source) == QLatin1String("TOP");
        const bool englishWord = shown == QLatin1String(source) && !danishTop;
        if (shown.isEmpty() || shown != shown.toUpper() || englishWord) {
          std::fprintf(stderr, "language.cpp: %s: the face %s is '%s', not a face word in capitals\n",
                       qPrintable(name), source, qPrintable(shown));
          ++failures;
        }
      }
    }
  }
  // Slovak uses a separate plural form for the counts 2–4.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_sk.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Slovenčina"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n annotation(s)";
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 1) ==
          QStringLiteral("%n poznámka"));
    for (const int count : {2, 3, 4}) {
      CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, count) ==
            QStringLiteral("%n poznámky"));
    }
    for (const int count : {0, 5, 11, 21}) {
      CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, count) ==
            QStringLiteral("%n poznámok"));
    }
    QTranslator qt;
    CHECK(qt.load(folder.filePath(QStringLiteral("qtbase_sk.qm"))));
    CHECK(!qt.translate("QFileDialog", "File &name:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Look in:").isEmpty() ||
          !qt.translate("QFileDialog", "&Look in:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Files of type:").isEmpty() ||
          !qt.translate("QFileDialog", "Files of &type:").isEmpty());
    CHECK(qt.translate("QDialogButtonBox", "Cancel") == QStringLiteral("Zrušiť"));
    // Qt's catalogue has no macOS application menu texts: qt_dialogs_sk.ts
    // adds them (app.ui-macos-language-sk).
    CHECK(qt.translate("MAC_APPLICATION_MENU", "Quit %1") == QStringLiteral("Ukončiť %1"));
    CHECK(qt.translate("QCocoaMenuItem", "Select All") == QStringLiteral("Vybrať všetko"));
  }
  // Slovenian (mitcad#4063): the displayed name, Qt's four forms and native file dialogs.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_sl.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Slovenščina"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n annotation(s)";
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 1) == QStringLiteral("%n oznaka"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 2) == QStringLiteral("%n oznaki"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 4) == QStringLiteral("%n oznake"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 0) == QStringLiteral("%n oznak"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 11) == QStringLiteral("%n oznak"));
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 102) == QStringLiteral("%n oznaki"));
    QTranslator qt;
    CHECK(qt.load(folder.filePath(QStringLiteral("qtbase_sl.qm"))));
    CHECK(!qt.translate("QFileDialog", "File &name:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Look in:").isEmpty() ||
          !qt.translate("QFileDialog", "&Look in:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Files of type:").isEmpty() ||
          !qt.translate("QFileDialog", "Files of &type:").isEmpty());
    CHECK(qt.translate("QPlatformTheme", "Cancel") == QStringLiteral("Prekliči"));
    CHECK(qt.translate("QPlatformTheme", "Save") == QStringLiteral("Shrani"));
  }
  // Danish (mitcad#4064): the displayed language name and representative Qt plural forms.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_da.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Dansk"));
    CHECK(mitcad::catalogueText(file, "QObject", "Extrude") == QStringLiteral("Ekstrudér"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n annotation(s)";
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 1) == QStringLiteral("%n annotering"));
    for (const int count : {0, 2, 17}) {
      CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, count) == QStringLiteral("%n annoteringer"));
    }
  }
  // Estonian (mitcad#4065): the displayed language name and representative Qt plural forms.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_et.qm"));
    CHECK(QFileInfo::exists(file));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Eesti"));
    CHECK(mitcad::catalogueText(file, "QObject", "Extrude") == QStringLiteral("Ekstrudeeri"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    const char* text = "%n point(s)";
    CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, 1) == QStringLiteral("%n punkt"));
    for (const int count : {0, 2, 17}) {
      CHECK(catalogue.translate("mitcad::BrowserPanel", text, nullptr, count) == QStringLiteral("%n punkti"));
    }
    // The pinned Qt release has no Estonian QtBase catalogue. The bundled
    // supplement provides the standard dialog keys where Qt has no catalogue.
    QTranslator qt;
    CHECK(qt.load(folder.filePath(QStringLiteral("qtbase_et.qm"))));
    CHECK(!qt.translate("QFileDialog", "File &name:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Look in:").isEmpty() ||
          !qt.translate("QFileDialog", "&Look in:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Files of type:").isEmpty() ||
          !qt.translate("QFileDialog", "Files of &type:").isEmpty());
    const QString cancel = qt.translate("QPlatformTheme", "Cancel");
    CHECK(!cancel.isEmpty() && cancel != QStringLiteral("Cancel"));
  }
  // Turkish (mitcad#4513) uses one form for every count and ships Qt's own dialogs.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_tr.qm"));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Türkçe"));
    CHECK(mitcad::catalogueText(file, "QObject", "Extrude") == QStringLiteral("Ekstrüzyon"));
    CHECK(mitcad::catalogueText(file, "ViewCube", "RIGHT") == QStringLiteral("SAĞ"));
    CHECK(mitcad::catalogueText(file, "ViewCube", "TOP") == QStringLiteral("ÜST"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    for (const int count : {0, 1, 2, 17}) {
      CHECK(catalogue.translate("mitcad::BrowserPanel", "%n point(s)", nullptr, count) == QStringLiteral("%n nokta"));
    }
    QTranslator qt;
    CHECK(qt.load(folder.filePath(QStringLiteral("qtbase_tr.qm"))));
    CHECK(qt.translate("QFileDialog", "File &name:") == QStringLiteral("Dosya a&dı:"));
    CHECK(!qt.translate("QFileDialog", "Look in:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Files of type:").isEmpty());
  }
  // Vietnamese (mitcad#5655) uses one form for every count. The pinned Qt
  // has no Vietnamese catalogue: MitCad's supplement gives its dialogs.
  {
    const QString file = folder.filePath(QStringLiteral("mitcad_vi.qm"));
    CHECK(mitcad::catalogueText(file, "LanguageName", "English") == QStringLiteral("Tiếng Việt"));
    CHECK(mitcad::catalogueText(file, "QObject", "Extrude") == QStringLiteral("Đùn"));
    CHECK(mitcad::catalogueText(file, "ViewCube", "RIGHT") == QStringLiteral("PHẢI"));
    CHECK(mitcad::catalogueText(file, "ViewCube", "TOP") == QStringLiteral("TRÊN"));
    QTranslator catalogue;
    CHECK(catalogue.load(file));
    for (const int count : {0, 1, 2, 17}) {
      CHECK(catalogue.translate("mitcad::BrowserPanel", "%n point(s)", nullptr, count) == QStringLiteral("%n điểm"));
    }
    QTranslator qt;
    CHECK(qt.load(folder.filePath(QStringLiteral("qtbase_vi.qm"))));
    CHECK(!qt.translate("QFileDialog", "File &name:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Look in:").isEmpty());
    CHECK(!qt.translate("QFileDialog", "Files of type:").isEmpty());
    CHECK(qt.translate("QPlatformTheme", "Cancel") == QStringLiteral("Hủy"));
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
  // Korean (mitcad#3806): its own name and one Qt plural form for every count.
  {
    const QString korean = folder.filePath(QStringLiteral("mitcad_ko.qm"));
    CHECK(QFileInfo::exists(korean));
    CHECK(mitcad::catalogueText(korean, "LanguageName", "English") == QStringLiteral("한국어"));
    QTranslator plain;
    CHECK(plain.load(korean));
    for (const int count : {0, 1, 2, 17}) {
      CHECK(plain.translate("mitcad::BrowserPanel", "%n annotation(s)", nullptr, count) ==
            QStringLiteral("주석 %n개"));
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
