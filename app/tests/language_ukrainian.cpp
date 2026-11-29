// SPDX-License-Identifier: MIT
#include "UnitTests.hpp"
#include "framework/Language.hpp"

#include <cstdio>

#include <QApplication>
#include <QDir>
#include <QFontDatabase>
#include <QRawFont>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {
int ukrainianLanguageTests() {
  int failures = 0;
  const auto check = [&failures](bool condition, const char* description) {
    if (!condition) {
      std::fprintf(stderr, "language_ukrainian.cpp: %s\n", description);
      ++failures;
    }
  };

  const QStringList available{QStringLiteral("fi"), QStringLiteral("uk")};
  const auto choice =
      mitcad::chooseLanguage({}, {}, {}, {QStringLiteral("uk-UA"), QStringLiteral("en")}, available);
  check(choice.code == QStringLiteral("uk"), "the system locale uk-UA uses the Ukrainian catalogue");

  // A test's offscreen platform may have no font at all (mitcad#2753: on
  // Windows it reads the fonts of Qt's own lib/fonts, which Qt no longer
  // ships, not the system's): then there is no glyph to check, said, not
  // failed.
  const bool cyrillicFonts = !QFontDatabase::families(QFontDatabase::Cyrillic).isEmpty();
  if (!cyrillicFonts) {
    std::fprintf(stderr,
                 "language_ukrainian.cpp: note: the %s platform has no font for Cyrillic; its glyph check is left out\n",
                 QApplication::platformName().toUtf8().constData());
  }
  const QRawFont font =
      cyrillicFonts ? QRawFont::fromFont(QApplication::font(), QFontDatabase::Cyrillic) : QRawFont();
  check(!cyrillicFonts || font.isValid(), "Qt provides a Cyrillic font for the default interface");
  if (font.isValid()) {
    const QString alphabet = QStringLiteral("АБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯ"
                                            "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя");
    for (const QChar letter : alphabet) {
      if (!font.supportsCharacter(letter)) {
        std::fprintf(stderr, "language_ukrainian.cpp: the UI font has no glyph for U+%04X\n",
                     static_cast<unsigned int>(letter.unicode()));
        ++failures;
      }
    }
  }

#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  const QString file = folder.filePath(QStringLiteral("mitcad_uk.qm"));
  QTranslator translator;
  const bool loaded = translator.load(file);
  check(loaded, "the build provides the Ukrainian catalogue");
  if (!loaded) return failures;
  check(translator.translate("LanguageName", "English") == QStringLiteral("Українська"),
        "the catalogue gives the Ukrainian language's own name");
  check(translator.translate("QObject", "Extrude") == QStringLiteral("Витягування"),
        "the catalogue translates Extrude");
  check(translator.translate("Choice", "Profile Plane") == QStringLiteral("Площина профілю"),
        "the catalogue translates dynamic Extrude choices");
  check(translator.translate("Choice", "Rest") == QStringLiteral("Опора"),
        "the plastic feature uses a support rather than an initial joint position");
  check(translator.translate("mitcad::AutoselectPanel", "Drawings") ==
            QStringLiteral("Накреслені профілі"),
        "Autoselect names drawn sketch profiles");
  check(translator.translate("ModelMessage", "a feature does not exist") == QStringLiteral("Операція не існує"),
        "the catalogue provides the Ukrainian model message");

  const auto annotations = [&translator](int count) {
    return translator.translate("mitcad::BrowserPanel", "%n annotation(s)", nullptr, count);
  };
  check(annotations(1) == QStringLiteral("%n анотація"), "one annotation uses the singular form");
  check(annotations(2) == QStringLiteral("%n анотації"), "two annotations use the few form");
  check(annotations(5) == QStringLiteral("%n анотацій"), "five annotations use the many form");
  check(annotations(11) == QStringLiteral("%n анотацій"), "eleven annotations use the many form");
  check(annotations(21) == QStringLiteral("%n анотація"), "twenty-one annotations use the singular form");
  check(annotations(22) == QStringLiteral("%n анотації"), "twenty-two annotations use the few form");
#endif
  return failures;
}
} // namespace

MITCAD_UNIT_TEST(ukrainianLanguageTests);
