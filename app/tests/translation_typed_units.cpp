// SPDX-License-Identifier: MIT
// The texts that give a value to type as their example keep its number and
// its unit as they are typed in every catalogue of
// app/translations/languages.txt (mitcad#6781, mitcad#6783): "40 in" had
// become the preposition ("40 v", "40 fil", "40 i") or the language's word for
// inch ("40 tommer"), "90 deg" the word for degree and "0.00" "0. 00", which a
// field does not read. The sketch value's tooltip also says what renames the
// parameter as it is typed, a name, an equals sign and a value (mitcad#6785,
// mitcad#6835).
#include "UnitTests.hpp"

#include <cstdio>

#include <QDir>
#include <QFile>
#include <QRegularExpression>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {

#if defined(MITCAD_TEST_TRANSLATIONS_DIR) && defined(MITCAD_TEST_LANGUAGES_LIST)

int failures = 0;

void check(bool condition, const QString& what) {
  if (!condition) {
    std::fprintf(stderr, "translation_typed_units.cpp: %s\n", what.toUtf8().constData());
    ++failures;
  }
}

// A value to type: its number and its unit (null: a number alone).
struct Example {
  const char* number;
  const char* unit;
};

// A text, its context and the examples it gives (a null number: none).
struct Text {
  const char* context;
  const char* source;
  Example examples[2];
};

// The tooltip of a dimension's value editor in a sketch.
constexpr const char* kSketchContext = "mitcad::sketch::SketchController";
constexpr const char* kSketchValue = "A value or an expression, such as 20, 2 in or d1 * 2; name = value renames";

const Text kTexts[] = {
    // Feed per Minute's tooltip in the CNC operations' panels.
    {"mitcad::MainWindow",
     "A length per minute: 1200 mm or 40 in; empty: the tool's",
     {{"1200", "mm"}, {"40", "in"}}},
    // The refusal of the format of text(x; format).
    {"ModelMessage",
     "“%1” is not a number format such as \"0.00\" or \"0.0 in\"",
     {{"0.00", nullptr}, {"0.0", "in"}}},
    {kSketchContext, kSketchValue, {{"2", "in"}, {nullptr, nullptr}}},
    // What an angle's input takes, in the refusal of another value.
    {"ModelMessage",
     "a number in radians or an angle with its unit (\"90 deg\")",
     {{"90", "deg"}, {nullptr, nullptr}}},
    // The tooltip of a size's name in the thread library's dialog.
    {"QObject",
     "The size's name, unique within its list, such as RMS 0.8 in - 36",
     {{"0.8", "in"}, {nullptr, nullptr}}},
};

// What the sketch value's tooltip says to type to rename the parameter, and the
// ending the catalogue had, which read "value renames" as what to type.
struct RenameHint {
  const char* code;
  const char* typed;
  const char* oldEnding;
};

// Catalogues mitcad#6785 corrected; a merge lost five of them (da, mt, sk, sl
// and sv, mitcad#6835).
const RenameHint kRenameHints[] = {
    {"da", "navn = værdi", "navn = omdøber værdi"},
    {"ga", "ainm = luach", "ainm = athainmnítear luach"},
    {"lt", "pavadinimas = reikšmė", "vardas = reikšmės pervardai"},
    {"lv", "nosaukums = vērtība", "nosaukums = vērtības pārdēvē"},
    {"mt", "isem = valur", "isem = valur rename"},
    {"nl", "naam = waarde", "naam = naam van de waarde wijzigen"},
    {"sk", "názov = hodnota", "názov = premenovanie hodnoty"},
    {"sl", "ime = vrednost", "ime = preimenovanje vrednosti"},
    {"sv", "namn = värde", "namn = byter namn på värde"},
    {"tr", "ad = değer", "isim = değerin yeniden adlandırılması"},
};

// Whether the text has what is typed in whole words and not the old ending:
// the Maltese one begins with what is typed ("isem = valur rename").
bool saysRename(const QString& text, const RenameHint& hint) {
  const QString typed = QStringLiteral("(?<!\\p{L})") + QRegularExpression::escape(QString::fromUtf8(hint.typed)) +
                        QStringLiteral("(?!\\p{L})");
  return text.contains(QRegularExpression(typed)) && !text.contains(QString::fromUtf8(hint.oldEnding));
}

// Whether the text has the example as it is typed: the number, a space
// (ordinary or nonbreaking) and the unit, not a longer number nor a word that
// begins with the unit ("40 inç"). Japanese writes on after the unit without
// a space, so only a Latin letter makes it another word.
bool hasExample(const QString& text, const Example& example) {
  QString pattern =
      QStringLiteral("(?<![0-9.,])") + QRegularExpression::escape(QString::fromLatin1(example.number));
  if (example.unit != nullptr) {
    pattern += QStringLiteral("[ \\x{a0}]") + QString::fromLatin1(example.unit) + QStringLiteral("(?!\\p{Latin})");
  } else {
    pattern += QStringLiteral("(?![0-9])");
  }
  return text.contains(QRegularExpression(pattern));
}

// The example as the text should give it.
QString typedForm(const Example& example) {
  const QString number = QString::fromLatin1(example.number);
  return example.unit == nullptr ? number : number + QLatin1Char(' ') + QString::fromLatin1(example.unit);
}

// Whether the quoted %1 has no ordinary space beside it (“ %1 ”). French
// has nonbreaking spaces inside its quotes.
bool quotesTight(const QString& text) {
  return text.contains(QRegularExpression(QStringLiteral("(?<! )%1(?! )")));
}

// The languages of languages.txt but English (en: its plural forms only).
QStringList languageCodes() {
  QFile file(QStringLiteral(MITCAD_TEST_LANGUAGES_LIST));
  if (!file.open(QIODevice::ReadOnly)) {
    return {};
  }
  QStringList codes;
  const QStringList lines = QString::fromUtf8(file.readAll()).split(QLatin1Char('\n'));
  for (const QString& line : lines) {
    const QString code = line.section(QLatin1Char('#'), 0, 0).simplified().section(QLatin1Char(' '), 0, 0);
    if (!code.isEmpty() && code != QLatin1String("en")) {
      codes << code;
    }
  }
  return codes;
}

// The check itself: the forms the catalogues had are not the example.
void exampleTests() {
  const struct {
    Example example;
    const char* text;
    bool has;
  } cases[] = {
      {{"40", "in"}, "1200 mm or 40 in; empty", true},
      {{"40", "in"}, "1200 mmや40 inなど", true},
      {{"40", "in"}, "40\u00a0in", true},
      {{"40", "in"}, "40 v;", false},
      {{"40", "in"}, "40 fil;", false},
      {{"40", "in"}, "40 i;", false},
      {{"40", "in"}, "40 tommer;", false},
      {{"40", "in"}, "40 inç;", false},
      {{"40", "in"}, "140 in;", false},
      {{"40", "in"}, "40in;", false},
      {{"2", "in"}, "20, 2 in or d1 * 2", true},
      {{"2", "in"}, "20、2 in、d1 * 2", true},
      {{"2", "in"}, "20, 2 i eller d1 * 2", false},
      {{"2", "in"}, "20, 2 v alebo d1 * 2", false},
      {{"2", "in"}, "20, 2 fil jew d1 * 2", false},
      {{"90", "deg"}, "(\"90 deg\")", true},
      {{"90", "deg"}, "(\"90 derece\")", false},
      {{"90", "deg"}, "(\"90 độ\")", false},
      {{"0.8", "in"}, "RMS 0.8 in - 36", true},
      {{"0.8", "in"}, "RMS 0.8 trong - 36", false},
      {{"0.00", nullptr}, "\"0.00\" or \"0.0 in\"", true},
      {{"0.00", nullptr}, "\"0. 00\" ya da \"0.0 in\"", false},
      {{"0.00", nullptr}, "\"0.000\"", false},
  };
  for (const auto& entry : cases) {
    const QString text = QString::fromUtf8(entry.text);
    check(hasExample(text, entry.example) == entry.has,
          typedForm(entry.example) + (entry.has ? QStringLiteral(" is in: ") : QStringLiteral(" is not in: ")) + text);
  }
  check(quotesTight(QStringLiteral("“%1” is")), QStringLiteral("quotes without spaces are tight"));
  check(quotesTight(QStringLiteral("«\u00a0%1\u00a0» est")), QStringLiteral("nonbreaking spaces in quotes are French"));
  check(!quotesTight(QStringLiteral("“ %1 ” is")), QStringLiteral("quotes with spaces are not tight"));
}

// The check of the rename hint refuses the endings the catalogues had.
void renameHintTests() {
  for (const RenameHint& hint : kRenameHints) {
    const QString code = QString::fromLatin1(hint.code);
    const QString start = QStringLiteral("20, 2 in, d1 * 2; ");
    const QString oldText = start + QString::fromUtf8(hint.oldEnding);
    const QString newText = start + QString::fromUtf8(hint.typed);
    check(!saysRename(oldText, hint), code + QStringLiteral(": the old rename hint is refused: ") + oldText);
    check(saysRename(newText, hint), code + QStringLiteral(": the rename hint is accepted: ") + newText);
  }
}

void catalogueTests() {
  const QStringList codes = languageCodes();
  check(!codes.isEmpty(), QStringLiteral("languages.txt names the languages"));
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  for (const QString& code : codes) {
    QTranslator catalogue;
    if (!catalogue.load(folder.filePath(QStringLiteral("mitcad_%1.qm").arg(code)))) {
      check(false, QStringLiteral("%1: the catalogue loads").arg(code));
      continue;
    }
    for (const Text& text : kTexts) {
      const QString shown = catalogue.translate(text.context, text.source);
      if (shown.isEmpty()) {
        check(false, QStringLiteral("%1: \"%2\" is translated").arg(code, QString::fromUtf8(text.source)));
        continue;
      }
      for (const Example& example : text.examples) {
        if (example.number == nullptr) {
          break;
        }
        check(hasExample(shown, example),
              QStringLiteral("%1: the example %2 as it is typed, not \"%3\"").arg(code, typedForm(example), shown));
      }
      if (QString::fromUtf8(text.source).contains(QLatin1String("%1"))) {
        check(quotesTight(shown), code + QStringLiteral(": no spaces inside the quotes of: ") + shown);
      }
    }
    for (const RenameHint& hint : kRenameHints) {
      if (code == QLatin1String(hint.code)) {
        const QString shown = catalogue.translate(kSketchContext, kSketchValue);
        check(saysRename(shown, hint), QStringLiteral("%1: \"%2\" is what renames the parameter, not \"%3\"")
                                           .arg(code, QString::fromUtf8(hint.typed), shown));
      }
    }
  }
  for (const RenameHint& hint : kRenameHints) {
    check(codes.contains(QLatin1String(hint.code)),
          QStringLiteral("languages.txt names %1").arg(QLatin1String(hint.code)));
  }
}

#endif

} // namespace

int translationTypedUnitsTests() {
#if defined(MITCAD_TEST_TRANSLATIONS_DIR) && defined(MITCAD_TEST_LANGUAGES_LIST)
  failures = 0;
  exampleTests();
  renameHintTests();
  catalogueTests();
  return failures;
#else
  std::fprintf(stderr, "translation_typed_units.cpp: note: the build has no catalogues; nothing to check\n");
  return 0;
#endif
}

MITCAD_UNIT_TEST(translationTypedUnitsTests);
