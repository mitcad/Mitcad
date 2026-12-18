// SPDX-License-Identifier: MIT
// Fine as the opposite of Coarse (mitcad#5195): a hole's fit (the Choice
// labels Fine, Normal and Coarse, commands/HoleSizes.hpp) and the Stock
// Detail menu's degree of detail are a fine size or detail in every
// catalogue, not a word for "good", "OK", "finished" or "the end", and
// carry no full stop. In Slovak, the reported case: Jemné and Hrubé.
#include "UnitTests.hpp"

#include <cstdio>

#include <QDir>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {

#ifdef MITCAD_TEST_TRANSLATIONS_DIR

int failures = 0;

void check(bool condition, const QString& what) {
  if (!condition) {
    std::fprintf(stderr, "translation_fine_coarse.cpp: %s\n", what.toUtf8().constData());
    ++failures;
  }
}

// The contexts that show Fine beside Coarse.
const char* const kContexts[] = {"Choice", "mitcad::CamPlayerDock"};

// Words for "good", "OK", "finished" or "the end" the catalogues used for
// Fine (lower case, compared with the whole label).
const char* const kWrong[] = {
    "ok",    "okay",  "dobre", "dobře",  "dobro",    "dobrze",       "gerai",   "geras", "labi",
    "hea",   "goed",  "konec", "tmiem",  "gut",      "bra",          "godt",    "hyvä",  "bien",
    "bueno", "bom",   "bem",   "bene",   "buono",    "bine",         "jó",      "iyi",   "tamam",
    "tajjeb", "добре", "добро", "καλά", "hotovo", "go maith", "críochnaithe", "rendben"};

void catalogueTests(const QString& code, const QTranslator& translator) {
  for (const char* context : kContexts) {
    const QString where = QString::fromLatin1(context);
    const QString fine = translator.translate(context, "Fine");
    const QString coarse = translator.translate(context, "Coarse");
    // Italian's fine is the English word.
    check(!fine.isEmpty() && (fine != QStringLiteral("Fine") || code == QStringLiteral("it")),
          QStringLiteral("%1: Fine is translated in %2").arg(code, where));
    check(fine != coarse, QStringLiteral("%1: Fine and Coarse in %2 are told apart, not both \"%3\"")
                              .arg(code, where, fine));
    check(!fine.trimmed().endsWith(QLatin1Char('.')),
          QStringLiteral("%1: Fine in %2 is a label without a full stop, not \"%3\"").arg(code, where, fine));
    QString word = fine.trimmed().toLower();
    while (word.endsWith(QLatin1Char('.')) || word.endsWith(QLatin1Char('!'))) {
      word.chop(1);
    }
    for (const char* wrong : kWrong) {
      check(word != QString::fromUtf8(wrong),
            QStringLiteral("%1: Fine in %2 is the opposite of Coarse, not \"%3\" (good, OK or the end)")
                .arg(code, where, fine));
    }
  }
}

// The reported case: the Slovak hole fits and the Stock Detail menu.
void slovakTests(const QTranslator& translator) {
  check(translator.translate("Choice", "Fine") == QStringLiteral("Jemné"),
        QStringLiteral("sk: a hole's fit Fine is Jemné (\"%1\")").arg(translator.translate("Choice", "Fine")));
  check(translator.translate("Choice", "Coarse") == QStringLiteral("Hrubé"),
        QStringLiteral("sk: a hole's fit Coarse is Hrubé (\"%1\")").arg(translator.translate("Choice", "Coarse")));
  check(translator.translate("mitcad::CamPlayerDock", "Fine") == QStringLiteral("Jemné"),
        QStringLiteral("sk: the Stock Detail menu's Fine is Jemné"));
}

#endif

} // namespace

int translationFineCoarseTests() {
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  failures = 0;
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  QStringList codes;
  for (const QString& file : folder.entryList({QStringLiteral("mitcad_*.qm")}, QDir::Files, QDir::Name)) {
    const QString code = file.mid(7, file.size() - 10);
    // English's plural forms and the tests' pseudo-language are no language.
    if (code != QStringLiteral("en") && code != QStringLiteral("xx")) {
      codes.append(code);
    }
  }
  check(codes.size() >= 29, QStringLiteral("the build provides the languages' catalogues (%1 found)").arg(codes.size()));
  for (const QString& code : codes) {
    QTranslator translator;
    if (!translator.load(folder.filePath(QStringLiteral("mitcad_%1.qm").arg(code)))) {
      check(false, QStringLiteral("%1: the catalogue loads").arg(code));
      continue;
    }
    catalogueTests(code, translator);
    if (code == QStringLiteral("sk")) {
      slovakTests(translator);
    }
  }
  check(codes.contains(QStringLiteral("sk")), QStringLiteral("sk: the Slovak catalogue is built"));
  return failures;
#else
  std::fprintf(stderr, "translation_fine_coarse.cpp: note: the build has no catalogues; nothing to check\n");
  return 0;
#endif
}

MITCAD_UNIT_TEST(translationFineCoarseTests);
