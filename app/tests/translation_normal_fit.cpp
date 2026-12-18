// SPDX-License-Identifier: MIT
// A hole's Normal fit is not the Normal direction (mitcad#5197): the Fit
// input shows the medium fit, between Fine and Coarse, with a
// disambiguation of its own (commands/HoleCommands.cpp, shownFits), apart
// from the Choice label Normal of a direction normal to a face or a curve.
// In every catalogue the two are told apart, and the fit is never a word
// for the normal vector. In Slovak, the reported case: Normálne beside the
// direction's Normála.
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
    std::fprintf(stderr, "translation_normal_fit.cpp: %s\n", what.toUtf8().constData());
    ++failures;
  }
}

// The disambiguation the Fit input looks the medium fit up with.
const char* const kNormalFit = "A hole's fit: the medium one, between Fine and Coarse";

// The catalogues' words for a normal vector (lower case, compared with the
// whole label), which named the fit before.
const char* const kDirectionWords[] = {"normála",   "κάθετα",   "法线",    "法線",    "법선",   "法向",
                                       "normálach", "normāle",  "normalė", "normala", "нормала", "normale"};

bool directionWord(const QString& text) {
  const QString word = text.trimmed().toLower();
  for (const char* direction : kDirectionWords) {
    if (word == QString::fromUtf8(direction)) {
      return true;
    }
  }
  return false;
}

void catalogueTests(const QString& code, const QTranslator& translator) {
  const QString fit = translator.translate("Choice", "Normal", kNormalFit);
  const QString direction = translator.translate("Choice", "Normal");
  check(!fit.isEmpty(), QStringLiteral("%1: the hole's Normal fit is translated").arg(code));
  check(!direction.isEmpty(), QStringLiteral("%1: the Normal direction is translated").arg(code));
  check(fit != direction, QStringLiteral("%1: the hole's Normal fit and the Normal direction are told apart, not "
                                         "both \"%2\"")
                              .arg(code, fit));
  check(!directionWord(fit),
        QStringLiteral("%1: the hole's Normal fit is a medium fit, not \"%2\" (a normal vector)").arg(code, fit));
  check(fit.trimmed() == fit && !fit.endsWith(QLatin1Char('.')),
        QStringLiteral("%1: the hole's Normal fit is a label without a full stop, not \"%2\"").arg(code, fit));
  // The Stock Detail menu's Normal, beside Fine and Coarse, is a degree of
  // detail too (Italian's normale is the ordinary word as well as the
  // direction's).
  const QString detail = translator.translate("mitcad::CamPlayerDock", "Normal");
  check(!directionWord(detail) || code == QStringLiteral("it"),
        QStringLiteral("%1: the Stock Detail menu's Normal is a degree of detail, not \"%2\" (a normal vector)")
            .arg(code, detail));
}

// The reported case: the Slovak Fit input and the direction.
void slovakTests(const QTranslator& translator) {
  check(translator.translate("Choice", "Normal", kNormalFit) == QStringLiteral("Normálne"),
        QStringLiteral("sk: a hole's fit Normal is Normálne (\"%1\")")
            .arg(translator.translate("Choice", "Normal", kNormalFit)));
  check(translator.translate("Choice", "Normal") == QStringLiteral("Normála"),
        QStringLiteral("sk: the Normal direction stays Normála (\"%1\")").arg(translator.translate("Choice", "Normal")));
}

#endif

} // namespace

int translationNormalFitTests() {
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
  std::fprintf(stderr, "translation_normal_fit.cpp: note: the build has no catalogues; nothing to check\n");
  return 0;
#endif
}

MITCAD_UNIT_TEST(translationNormalFitTests);
