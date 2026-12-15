// SPDX-License-Identifier: MIT
// Paper Units of Drawing settings (mitcad#4580, GitHub #1598): the paper
// lengths of a drawing (Text Height, Center Line Reach, Extension Line Gap,
// Section Letter Gap, View Label Height, Grid) follow the drawing's own
// Paper Units, else the sheet's Units, else the design's; shown in that
// unit, and what is typed in it goes back to paper mm at the same physical
// length; a value shown and not edited reads back to the stored length.
#include "UnitTests.hpp"
#include "drawings/DrawingTools.hpp"
#include "drawings/PaperUnits.hpp"

#include <cmath>
#include <cstdio>
#include <optional>

#include <QChar>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_paper_units.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool near(std::optional<double> value, double expected) {
  return value && std::abs(*value - expected) < 1e-9;
}

} // namespace

int drawingPaperUnitsTests() {
  using namespace mitcad::drawings;
  const QString in = QStringLiteral("in");
  const QString mm = QStringLiteral("mm");
  const QString nbsp(QChar(0x00A0));

  // Which unit: the drawing's choice, else the sheet's, else the design's;
  // mm for none or a word that is not a unit.
  CHECK(paperUnit(QString(), QString(), in) == in);
  CHECK(paperUnit(QString(), mm, in) == mm);
  CHECK(paperUnit(QStringLiteral("cm"), mm, in) == QStringLiteral("cm"));
  CHECK(paperUnit(in, QString(), mm) == in);
  CHECK(paperUnit(QString(), QString(), QString()) == mm);
  CHECK(paperUnit(QStringLiteral("furlong"), QString(), in) == mm);

  // Millimetres show as the fields always did.
  CHECK(paperLengthText(3.5, mm) == QStringLiteral("3.5"));
  CHECK(paperLengthText(-2.5, mm) == QStringLiteral("-2.5"));
  CHECK(paperLengthText(1.5, QStringLiteral("furlong")) == QStringLiteral("1.5"));
  CHECK(paperLengthCaption(5.0, mm) == QStringLiteral("5") + nbsp + mm);
  // Inches: the defaults' physical sizes in six decimals; whole fractions
  // exactly.
  CHECK(paperLengthText(3.5, in) == QStringLiteral("0.137795"));
  CHECK(paperLengthText(5.0, in) == QStringLiteral("0.19685"));
  CHECK(paperLengthText(6.35, in) == QStringLiteral("0.25"));
  CHECK(paperLengthText(-2.54, in) == QStringLiteral("-0.1"));
  CHECK(paperLengthText(0.0, in) == QStringLiteral("0"));
  CHECK(paperLengthCaption(12.7, in) == QStringLiteral("0.5") + nbsp + in);
  CHECK(paperLengthCaption(1.0, in) == QStringLiteral("0.03937") + nbsp + in);
  // Other units of the table.
  CHECK(paperLengthText(3.5, QStringLiteral("cm")) == QStringLiteral("0.35"));
  CHECK(paperLengthText(3.5, QStringLiteral("mil")) == QStringLiteral("137.795"));
  CHECK(paperLengthText(0.1, QStringLiteral("um")) == QStringLiteral("100"));

  // Typed in the unit: back to paper mm at the same length; a decimal
  // comma, a unit written after the number; anything else refused.
  CHECK(near(paperLengthMillimetres(QStringLiteral("0.25"), in), 6.35));
  CHECK(near(paperLengthMillimetres(QStringLiteral("0,25"), in), 6.35));
  CHECK(near(paperLengthMillimetres(QStringLiteral("-0.1"), in), -2.54));
  CHECK(near(paperLengthMillimetres(QStringLiteral("2 mm"), in), 2.0));
  CHECK(near(paperLengthMillimetres(QStringLiteral("2,5 mm"), in), 2.5));
  CHECK(near(paperLengthMillimetres(QStringLiteral("0.1 in"), mm), 2.54));
  CHECK(near(paperLengthMillimetres(QStringLiteral("3.5"), mm), 3.5));
  CHECK(near(paperLengthMillimetres(QStringLiteral("0.5"), QStringLiteral("cm")), 5.0));
  CHECK(near(paperLengthMillimetres(QStringLiteral("100"), QStringLiteral("mil")), 2.54));
  CHECK(!paperLengthMillimetres(QStringLiteral("d1 * 2"), in));
  CHECK(!paperLengthMillimetres(QStringLiteral("two"), in));
  CHECK(!paperLengthMillimetres(QString(), in));
  // 0.25 in is exactly 6.35 mm, as the field sends it.
  CHECK(paperLengthMillimetres(QStringLiteral("0.25"), in) == 6.35);
  CHECK(paperMillimetreValue(6.35) == QStringLiteral("6.35"));
  CHECK(paperMillimetreValue(-2.54) == QStringLiteral("-2.54"));
  CHECK(paperMillimetreValue(3.175).toDouble() == 3.175);
  const double fine = 0.1234567891;
  CHECK(paperMillimetreValue(fine).toDouble() == fine);

  // A limit typed as the refusal names it is the limit: 1.8 mm shows as
  // 0.070866 in, which is 1.7999964 mm.
  const std::optional<double> lowest = paperLengthMillimetres(paperLengthText(1.8, in), in);
  CHECK(lowest && *lowest < 1.8);
  CHECK(lowest && paperLengthWithin(*lowest, 1.8, 20.0, in) == 1.8);
  const std::optional<double> highest = paperLengthMillimetres(paperLengthText(100.0, in), in);
  CHECK(highest && *highest > 100.0);
  CHECK(highest && paperLengthWithin(*highest, -100.0, 100.0, in) == 100.0);
  CHECK(paperLengthWithin(1.7, 1.8, 20.0, in) == 1.7);
  CHECK(paperLengthWithin(-2.54, -100.0, 100.0, in) == -2.54);

  // The choice itself in edit_drawing: a unit of the list, empty for the
  // sheet's Units, anything else refused.
  const QJsonObject chosen = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("paper_units"), in);
  CHECK(chosen.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing"));
  CHECK(chosen.value(QStringLiteral("paper_units")).toString() == in);
  const QJsonObject reset = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("paper_units"), QString());
  CHECK(reset.contains(QStringLiteral("paper_units")) && reset.value(QStringLiteral("paper_units")).isNull());
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("paper_units"), QStringLiteral("furlong")).isEmpty());
  // A length typed in inches goes to edit_drawing in paper mm.
  const QJsonObject gap = drawingDefaultsEdit(
      QStringLiteral("D1"), QStringLiteral("extension_gap"),
      paperMillimetreValue(*paperLengthMillimetres(QStringLiteral("0.05"), in)));
  CHECK(gap.value(QStringLiteral("extension_gap")).toDouble() == 1.27);
  const QJsonObject reach = drawingDefaultsEdit(
      QStringLiteral("D1"), QStringLiteral("center_reach"),
      paperMillimetreValue(*paperLengthMillimetres(QStringLiteral("-0.1"), in)));
  CHECK(std::abs(reach.value(QStringLiteral("center_reach")).toDouble() + 2.54) < 1e-9);
  const QJsonObject custom =
      drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("grid"), paperMillimetreValue(12.7));
  CHECK(custom.value(QStringLiteral("grid")).toDouble() == 12.7);

  // Every length a drawing keeps, shown in inches and typed back as shown,
  // stays within the shown resolution of what was stored; the fields keep
  // the stored length itself while their text is not edited.
  for (const double stored : {3.5, 1.0, 1.5, 5.0, 2.5, 0.1, 100.0, 20.0, 1.8}) {
    const std::optional<double> again = paperLengthMillimetres(paperLengthText(stored, in), in);
    CHECK(again && std::abs(*again - stored) < 1e-4);
  }

  // The Grid field takes any step typed from 0.1 to 100 mm (mitcad#4703),
  // a decimal point or comma, in the paper unit; a choice by its caption is
  // its own step, also where the caption reads back a little off.
  {
    const QString mm = QStringLiteral("mm");
    QList<QPair<QString, QString>> steps;
    for (const double step : {1.0, 2.0, 5.0, 10.0}) {
      steps.append({QString::number(step), paperLengthCaption(step, mm)});
    }
    CHECK(paperGridStep(QStringLiteral("0.5"), steps, mm) == 0.5);
    CHECK(paperGridStep(QStringLiteral("2,5"), steps, mm) == 2.5);
    CHECK(paperGridStep(QStringLiteral(" 0.25 "), steps, mm) == 0.25);
    CHECK(paperGridStep(QStringLiteral("0.25 mm"), steps, mm) == 0.25);
    CHECK(paperGridStep(paperLengthCaption(10.0, mm), steps, mm) == 10.0);
    CHECK(paperGridStep(QStringLiteral("10 MM"), steps, mm) == 10.0);
    CHECK(paperGridStep(QStringLiteral("0.1"), steps, mm) == 0.1);
    CHECK(paperGridStep(QStringLiteral("100"), steps, mm) == 100.0);
    for (const char* bad : {"0.05", "200", "abc", "", "0", "-1", "100.01", "inf", "nan", "1+1"}) {
      CHECK(!paperGridStep(QString::fromLatin1(bad), steps, mm));
    }
    QList<QPair<QString, QString>> inches;
    for (const double step : {1.0, 2.0, 5.0, 10.0}) {
      inches.append({QString::number(step), paperLengthCaption(step, in)});
    }
    CHECK(paperGridStep(paperLengthCaption(5.0, in), inches, in) == 5.0);
    const std::optional<double> half = paperGridStep(QStringLiteral("0.5"), inches, in);
    CHECK(half && std::abs(*half - 12.7) < 1e-9);
    CHECK(paperGridStep(QStringLiteral("2 mm"), inches, in) == 2.0);
    CHECK(paperGridStep(paperLengthText(kPaperGridStepMin, in), inches, in) == kPaperGridStepMin);
    CHECK(paperGridStep(paperLengthText(kPaperGridStepMax, in), inches, in) == kPaperGridStepMax);
    CHECK(!paperGridStep(QStringLiteral("5"), inches, in));
    // What the field sends is what the model's grid takes.
    const std::optional<double> typed = paperGridStep(QStringLiteral("0.25"), steps, mm);
    CHECK(typed.has_value());
    const QJsonObject quarter =
        drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("grid"), paperMillimetreValue(typed.value_or(0.0)));
    CHECK(quarter.value(QStringLiteral("grid")).toDouble() == 0.25);
  }
  return failures;
}
MITCAD_UNIT_TEST(drawingPaperUnitsTests);
