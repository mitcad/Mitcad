// SPDX-License-Identifier: MIT
// The Version History window's comparison in the interface language, part
// by part (mitcad#3148): the structure and the diff's fixed words are the
// application's own texts, the other parts go to the model's messages,
// and names, numbers and values stay as they are. In English the text
// comes back unchanged; in German the structure is translated.
#include "UnitTests.hpp"
#include "files/VersionComparison.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QDir>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& detail = QString()) {
  if (!condition) {
    std::fprintf(stderr, "version_comparison.cpp:%d: check failed: %s %s\n", line, expression, qPrintable(detail));
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)
#define CHECK_FOR(expr, detail) check((expr), #expr, __LINE__, (detail))

// A comparison as the diff's `plain_text` writes it (core/model-diff,
// `DesignDiff::to_plain_text`).
const char* const kComparison = "Summary: d3 20 mm -> 25 mm, features added: 1, features modified: 2\n"
                                "Parameters:\n"
                                "  d3 (Extrude1 distance): 20 mm -> 25 mm\n"
                                "  width = 30 mm: added\n"
                                "Timeline:\n"
                                "  Extrude1: distance 20 mm -> 25 mm; suppressed\n"
                                "  Sketch1: sketch entities: 8 -> 11, sketch entities added: 3\n"
                                "  Extrude2 (extrude): added after Extrude1\n"
                                "  Fillet1: moved after Extrude2\n"
                                "Occurrences:\n"
                                "  Bracket:1: placement moved by [10, 0, 0] mm and turned 90°\n"
                                "Geometry:\n"
                                "  Body1: volume 24000 -> 36000 mm^3 (+12000, +50%); area 6800 -> 7800 mm^2 (+1000, "
                                "+14.71%)\n"
                                "  Body2: added, volume 1000 mm^3, area 600 mm^2\n"
                                "  Total: volume 25000 mm^3, area 7400 mm^2 (the same)\n"
                                "  warning: the body could not be measured\n";

// The model's messages as a catalogue gives them: those of its templates
// marked, so that the test sees which parts went to them; any other text
// as it is.
QString marked(const QString& english) {
  static const QStringList templates{
      QStringLiteral("d3 20 mm -> 25 mm"),        QStringLiteral("features added: 1"),
      QStringLiteral("features modified: 2"),     QStringLiteral("distance 20 mm -> 25 mm"),
      QStringLiteral("sketch entities: 8 -> 11"), QStringLiteral("sketch entities added: 3"),
      QStringLiteral("the body could not be measured"),
  };
  return templates.contains(english) ? QStringLiteral("<%1>").arg(english) : english;
}

QString unchanged(const QString& english) { return english; }

} // namespace

int versionComparisonTests() {
  failures = 0;
  using mitcad::shownComparisonPart;
  using mitcad::shownVersionChanges;
  using mitcad::shownVersionComparison;
  const QString english = QString::fromUtf8(kComparison);
  // English: every part, word and line as it was.
  CHECK_FOR(shownVersionComparison(english, unchanged) == english, shownVersionComparison(english, unchanged));
  CHECK(shownVersionComparison(QStringLiteral("No differences\n"), unchanged) == QStringLiteral("No differences\n"));

  // Which parts are the model's: a feature's field line and a sketch's
  // counts (each a whole message), the summary's counts and a warning;
  // not the names, the fixed words or the forms with values.
  const QStringList lines = shownVersionComparison(english, marked).split(QLatin1Char('\n'));
  const QString all = lines.join(QLatin1Char('\n'));
  const auto has = [&lines](const char* line) { return lines.contains(QString::fromUtf8(line)); };
  CHECK_FOR(has("Summary: <d3 20 mm -> 25 mm>, <features added: 1>, <features modified: 2>"), all);
  CHECK_FOR(has("Parameters:"), all);
  CHECK_FOR(has("  width = 30 mm: added"), all);
  CHECK_FOR(has("  Extrude1: <distance 20 mm -> 25 mm>; suppressed"), all);
  CHECK_FOR(has("  Sketch1: <sketch entities: 8 -> 11>, <sketch entities added: 3>"), all);
  CHECK_FOR(has("  Extrude2 (extrude): added after Extrude1"), all);
  CHECK_FOR(has("  Bracket:1: placement moved by [10, 0, 0] mm and turned 90°"), all);
  CHECK_FOR(has("  Body2: added, volume 1000 mm^3, area 600 mm^2"), all);
  CHECK_FOR(has("  Total: volume 25000 mm^3, area 7400 mm^2 (the same)"), all);
  CHECK_FOR(has("  warning: <the body could not be measured>"), all);
  CHECK(shownComparisonPart(QStringLiteral("profiles region changed"), unchanged) ==
        QStringLiteral("profiles region changed"));
  CHECK(shownVersionChanges(QStringLiteral("no changes"), marked) == QStringLiteral("no changes"));

#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  // German, from the catalogue the build made: the structure and the fixed
  // words in the language (the catalogue's own texts, not literals here:
  // the public tree carries English only).
  QTranslator german;
  CHECK(german.load(QDir(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR)).filePath(QStringLiteral("mitcad_de.qm"))));
  CHECK(QCoreApplication::installTranslator(&german));
  const char* const own[] = {"No differences", "Summary: %1", "Timeline:", "added after %1", "suppressed",
                             "volume %1, area %2 (the same)"};
  for (const char* text : own) {
    const QString shown = QCoreApplication::translate("VersionComparison", text);
    CHECK_FOR(shown != QLatin1String(text), QString::fromUtf8(text));
  }
  const QString shown = shownVersionComparison(english, unchanged);
  CHECK_FOR(!shown.contains(QStringLiteral("Summary: ")), shown);
  CHECK_FOR(!shown.contains(QStringLiteral("\nTimeline:\n")), shown);
  CHECK_FOR(!shown.contains(QStringLiteral("added after Extrude1")), shown);
  CHECK_FOR(shown.contains(QStringLiteral("Extrude1")) && shown.contains(QStringLiteral("20 mm -> 25 mm")), shown);
  CHECK_FOR(shownVersionComparison(QStringLiteral("No differences"), unchanged) ==
                QCoreApplication::translate("VersionComparison", "No differences"),
            shown);
  QCoreApplication::removeTranslator(&german);
#endif
  return failures;
}
MITCAD_UNIT_TEST(versionComparisonTests);
