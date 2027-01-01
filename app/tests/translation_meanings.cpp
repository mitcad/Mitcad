// SPDX-License-Identifier: MIT
// One English word, two meanings (mitcad#4598): every language's catalogue
// tells apart Sketch's Finish (ending the sketch) and Drawing's Finish (a
// surface finish), the Fillet command (an edge rounding) and a fillet weld,
// the sheet-metal Bead and a weld's bead, a thread's Pitch and a roof's
// (mitcad#7614), Weld's type Fillet and the inside edges of Fillet's
// Topology; the lookups that show them use their own contexts
// (RibbonLabels, the welds list) or a disambiguation. The catalogues keep
// the numbers of the point, feed and tolerance limits and the licence
// identifiers exactly. In Hungarian, the reported case: the cut sheet is
// not the clipboard, flush is not in line.
#include "TranslationCatalogues.hpp"
#include "UnitTests.hpp"
#include "build/CutListTables.hpp"
#include "build/ListTables.hpp"
#include "framework/RibbonLabels.hpp"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QRegularExpression>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QTranslator>
#include <QVector>

#include <utility>

namespace {

mitcad::tests::CatalogueChecks checks("translation_meanings.cpp");

// The numbers a text writes, without their group and decimal separators
// ("2 000 000" and "2000000" alike, "0,000001" and "0.000001" alike); the
// placeholders (%1) are not numbers.
QSet<QString> numbersOf(QString text) {
  text.remove(QRegularExpression(QStringLiteral("%\\d+")));
  static const QRegularExpression number(QStringLiteral("\\d+(?:[.,\\x{00a0}\\x{202f} ]\\d+)*"));
  QSet<QString> numbers;
  auto match = number.globalMatch(text);
  while (match.hasNext()) {
    numbers.insert(match.next().captured(0).remove(QRegularExpression(QStringLiteral("\\D"))));
  }
  return numbers;
}

struct Text {
  const char* context;
  const char* source;
  const char* disambiguation = nullptr;
};

// Each pair is one English word in two meanings: the translations differ.
const std::pair<Text, Text> kTwoMeanings[] = {
    {{"RibbonLabel", "Finish"}, {"DrawingRibbonLabel", "Finish"}},
    {{"QObject", "Fillet"}, {"DrawingTools", "Fillet"}},
    {{"QObject", "Bead"}, {"WeldLabel", "Bead"}},
    {{"QObject", "Pitch"}, {"QObject", "Pitch", "a roof's slope"}},
    {{"Choice", "Fillet"}, {"Choice", "Fillet", "inside edges"}},
};

// Texts with limits: each number of the English is in the translation.
const Text kLimits[] = {
    {"QObject", "Points: from 1 to 2000000."},
    {"mitcad::MainWindow", "Most Points: from 1 to 20000000."},
    {"ModelMessage", "The cut feed must be more than 0 and at most 100000 mm/min."},
    {"ModelMessage", "the tolerance must be between 0.000001 and 1 mm, got %1"},
};

// Licence identifiers: never translated.
const char* const kLicences[] = {"CC BY 4.0",      "CC BY-NC 4.0",   "CC BY-SA 4.0",  "CC BY-NC-SA 4.0",
                                 "CERN OHL-P 2.0", "CERN OHL-S 2.0", "CERN OHL-W 2.0"};

void catalogueTests(const QString& code, const QTranslator& translator) {
  const auto tr = [&translator](const Text& text) {
    return translator.translate(text.context, text.source, text.disambiguation);
  };
  for (const auto& [first, second] : kTwoMeanings) {
    const QString a = tr(first);
    const QString b = tr(second);
    CHECK(!a.isEmpty() && !b.isEmpty(), QStringLiteral("%1: %2 is translated in %3 and %4")
                                            .arg(code, QString::fromUtf8(first.source),
                                                 QString::fromLatin1(first.context),
                                                 QString::fromLatin1(second.context)));
    CHECK(a != b, QStringLiteral("%1: %2 in %3 and in %4 are told apart, not both \"%5\"")
                      .arg(code, QString::fromUtf8(first.source), QString::fromLatin1(first.context),
                           QString::fromLatin1(second.context), a));
  }
  // Weld's Type in the panel and the welds list name a fillet weld alike.
  CHECK(translator.translate("Choice", "Fillet") == translator.translate("DrawingTools", "Fillet"),
        QStringLiteral("%1: Weld's type Fillet is the weld symbol's fillet weld").arg(code));
  for (const Text& limit : kLimits) {
    const QString translation = tr(limit);
    const QSet<QString> wanted = numbersOf(QString::fromUtf8(limit.source));
    const QSet<QString> found = numbersOf(translation);
    CHECK(!translation.isEmpty() && found.contains(wanted),
          QStringLiteral("%1: \"%2\" keeps its numbers, not \"%3\"")
              .arg(code, QString::fromUtf8(limit.source), translation));
  }
  for (const char* licence : kLicences) {
    const QString translation = translator.translate("ModelMessage", licence);
    CHECK(translation.isEmpty() || translation == QString::fromLatin1(licence),
          QStringLiteral("%1: the licence %2 stays as it is, not \"%3\"")
              .arg(code, QString::fromLatin1(licence), translation));
  }
}

// The reported case in Hungarian, through the code that looks the texts
// up: the toolbar's short labels and the welds list.
void hungarianTests(const QTranslator& translator) {
  CHECK(mitcad::defaultShortLabel(QStringLiteral("sketch.finish")) == QStringLiteral("Befejezés"),
        QStringLiteral("hu: Sketch's Finish ends the sketch"));
  CHECK(mitcad::defaultShortLabel(QStringLiteral("drawing.finish")) == QStringLiteral("Érdesség"),
        QStringLiteral("hu: Drawing's Finish is a surface finish"));
  CHECK(translator.translate("QObject", "Fillet") == QStringLiteral("Lekerekítés"),
        QStringLiteral("hu: the Fillet command rounds edges"));
  CHECK(translator.translate("QObject", "Bead") == QStringLiteral("Merevítőborda"),
        QStringLiteral("hu: the sheet-metal Bead"));

  QJsonObject weld;
  weld.insert(QStringLiteral("name"), QStringLiteral("Weld1"));
  weld.insert(QStringLiteral("kind"), QStringLiteral("fillet"));
  weld.insert(QStringLiteral("side"), QStringLiteral("arrow"));
  weld.insert(QStringLiteral("bead"), QStringLiteral("solid"));
  weld.insert(QStringLiteral("status"), QStringLiteral("ok"));
  weld.insert(QStringLiteral("size"), 4.0);
  weld.insert(QStringLiteral("welds"), 1);
  weld.insert(QStringLiteral("length"), 100.0);
  const QVector<mitcad::build::ListTable> tables = mitcad::build::weldsTables(QJsonArray{weld});
  CHECK(tables.size() == 1 && tables.first().columns.size() > 4 && !tables.first().rows.isEmpty(),
        QStringLiteral("hu: the welds list has its table"));
  if (tables.size() == 1 && tables.first().columns.size() > 4 && !tables.first().rows.isEmpty()) {
    CHECK(tables.first().columns.at(4) == QStringLiteral("Hegesztési varrat"),
          QStringLiteral("hu: the welds list's Bead column is a weld's bead, not \"%1\"")
              .arg(tables.first().columns.at(4)));
    const QString kind = tables.first().rows.first().at(1);
    CHECK(kind == QStringLiteral("Sarokvarrat"),
          QStringLiteral("hu: the welds list's fillet weld is a weld, not \"%1\"").arg(kind));
  }

  // Build's alignment previews: flush and in line are two things.
  CHECK(translator.translate("QObject", "flush") == QStringLiteral("egy síkban"), QStringLiteral("hu: flush"));
  CHECK(translator.translate("QObject", "in line") == QStringLiteral("egy vonalban"), QStringLiteral("hu: in line"));
  CHECK(translator.translate("QObject", "flush with %1") != translator.translate("QObject", "in line with %1"),
        QStringLiteral("hu: flush with a profile is not in line with it"));
  // The cut sheet is a cut layout; the clipboard keeps its word.
  CHECK(translator.translate("ModelMessage", "%1 is not a cut sheet") == QStringLiteral("A(z) %1 nem szabásterv"),
        QStringLiteral("hu: the cut sheet is a szabásterv"));
  CHECK(translator.translate("mitcad::ConfigurationsDialog", "The clipboard has no cells to paste.")
            .contains(QStringLiteral("vágólap")),
        QStringLiteral("hu: the clipboard stays vágólap"));
}

void everyLanguageTests() {
  const QStringList codes = mitcad::tests::languageCodes();
  CHECK(!codes.isEmpty(), QStringLiteral("languages.txt lists the languages"));
  for (const QString& code : codes) {
    if (const QTranslator* translator = CATALOGUE(code)) {
      catalogueTests(code, *translator);
    }
  }
}

// Danish: Suppress is not Delete. Finnish: the drag warning ends at the
// refusal it names, without a note for translators.
void danishAndFinnishTests() {
  if (const QTranslator* danish = CATALOGUE(QStringLiteral("da"))) {
    CHECK(danish->translate("mitcad::BrowserController", "Suppress %1") == QStringLiteral("Undertryk %1"),
          QStringLiteral("da: Suppress %1 suppresses"));
  }
  if (const QTranslator* finnish = CATALOGUE(QStringLiteral("fi"))) {
    const QString warning = finnish->translate("ModelMessage", "not held where it was dropped: %1");
    CHECK(warning.endsWith(QStringLiteral("%1")) && !warning.contains(QLatin1Char('\t')),
          QStringLiteral("fi: the drag warning ends at its refusal, not \"%1\"").arg(warning));
  }
}

} // namespace

int translationMeaningsTests() {
  return checks.run([] {
    everyLanguageTests();
    danishAndFinnishTests();
    if (QTranslator* hungarian = CATALOGUE(QStringLiteral("hu"))) {
      QCoreApplication::installTranslator(hungarian);
      hungarianTests(*hungarian);
      QCoreApplication::removeTranslator(hungarian);
    }
  });
}

MITCAD_UNIT_TEST(translationMeaningsTests);
