// SPDX-License-Identifier: MIT
// Fine as the opposite of Coarse (mitcad#5195): a hole's fit (the Choice
// labels Fine, Normal and Coarse, commands/HoleSizes.hpp) and the Stock
// Detail menu's degree of detail are a fine size or detail in every
// catalogue, not a word for "good", "OK", "finished" or "the end", and
// carry no full stop. In Slovak, the reported case: Jemné and Hrubé.
#include "TranslationCatalogues.hpp"
#include "UnitTests.hpp"

#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {

mitcad::tests::CatalogueChecks checks("translation_fine_coarse.cpp");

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
    CHECK(!fine.isEmpty() && (fine != QStringLiteral("Fine") || code == QStringLiteral("it")),
          QStringLiteral("%1: Fine is translated in %2").arg(code, where));
    CHECK(fine != coarse, QStringLiteral("%1: Fine and Coarse in %2 are told apart, not both \"%3\"")
                              .arg(code, where, fine));
    CHECK(!fine.trimmed().endsWith(QLatin1Char('.')),
          QStringLiteral("%1: Fine in %2 is a label without a full stop, not \"%3\"").arg(code, where, fine));
    QString word = fine.trimmed().toLower();
    while (word.endsWith(QLatin1Char('.')) || word.endsWith(QLatin1Char('!'))) {
      word.chop(1);
    }
    for (const char* wrong : kWrong) {
      CHECK(word != QString::fromUtf8(wrong),
            QStringLiteral("%1: Fine in %2 is the opposite of Coarse, not \"%3\" (good, OK or the end)")
                .arg(code, where, fine));
    }
  }
}

// The reported case: the Slovak hole fits and the Stock Detail menu.
void slovakTests(const QTranslator& translator) {
  CHECK(translator.translate("Choice", "Fine") == QStringLiteral("Jemné"),
        QStringLiteral("sk: a hole's fit Fine is Jemné (\"%1\")").arg(translator.translate("Choice", "Fine")));
  CHECK(translator.translate("Choice", "Coarse") == QStringLiteral("Hrubé"),
        QStringLiteral("sk: a hole's fit Coarse is Hrubé (\"%1\")").arg(translator.translate("Choice", "Coarse")));
  CHECK(translator.translate("mitcad::CamPlayerDock", "Fine") == QStringLiteral("Jemné"),
        QStringLiteral("sk: the Stock Detail menu's Fine is Jemné"));
}

} // namespace

int translationFineCoarseTests() {
  return checks.run([] {
    const QStringList codes = mitcad::tests::languageCodes();
    CHECK(codes.contains(QStringLiteral("sk")), QStringLiteral("languages.txt lists the languages, Slovak too"));
    for (const QString& code : codes) {
      const QTranslator* translator = CATALOGUE(code);
      if (translator == nullptr) {
        continue;
      }
      catalogueTests(code, *translator);
      if (code == QStringLiteral("sk")) {
        slovakTests(*translator);
      }
    }
  });
}

MITCAD_UNIT_TEST(translationFineCoarseTests);
