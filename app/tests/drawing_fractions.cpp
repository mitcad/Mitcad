// SPDX-License-Identifier: MIT
// Fractional inches on drawings (mitcad#5022): the Drawing settings' Length
// Display and Fraction Precision and a dimension's own display, precision
// and alternate units as the panels send them, and the architectural scales
// the scale fields offer and read, as the model writes them.
#include "UnitTests.hpp"
#include "drawings/DrawingTools.hpp"

#include <cmath>
#include <cstdio>
#include <optional>

#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_fractions.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool near(std::optional<double> value, double expected) { return value && std::abs(*value - expected) < 1e-12; }

// An architectural scale typed: its value and its text as the model writes
// it.
void expectScale(const char* typed, double expected, const char* written, int line) {
  QString normalized;
  const std::optional<double> scale = mitcad::drawings::scaleRatio(QString::fromUtf8(typed), &normalized);
  if (!near(scale, expected) || normalized != QString::fromUtf8(written)) {
    std::fprintf(stderr, "drawing_fractions.cpp:%d: \"%s\" read as %g \"%s\", not %g \"%s\"\n", line, typed,
                 scale.value_or(-1.0), normalized.toUtf8().constData(), expected, written);
    ++failures;
  }
}

#define EXPECT_SCALE(typed, expected, written) expectScale(typed, expected, written, __LINE__)

} // namespace

int drawingFractionsTests() {
  using namespace mitcad::drawings;
  failures = 0;

  // Drawing settings: Length Display and Fraction Precision.
  QJsonObject command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("length_display"),
                                            QStringLiteral("feet_inches"));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing"));
  CHECK(command.value(QStringLiteral("length_display")).toString() == QStringLiteral("feet_inches"));
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("length_display"), QStringLiteral("mm")).isEmpty());
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("fraction_precision"), QStringLiteral("16"));
  CHECK(command.value(QStringLiteral("fraction_precision")).toInt() == 16);
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("fraction_precision"), QString());
  CHECK(command.value(QStringLiteral("fraction_precision")).isNull());
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("fraction_precision"), QStringLiteral("10")).isEmpty());
  CHECK(fractionPrecisionChoices().size() == 6);
  CHECK(fractionPrecisionChoices().first().second == QStringLiteral("1/2"));
  CHECK(fractionPrecisionChoices().last() == qMakePair(QStringLiteral("64"), QStringLiteral("1/64")));
  CHECK(lengthDisplayChoices().size() == 3);

  // A dimension's own Length Display: Drawing's first, then the displays
  // and the units; its alternate units without Decimals.
  const auto own = dimensionDisplayChoices(true);
  CHECK(own.size() == 9);
  CHECK(own.first().first.isEmpty() && own.first().second == QStringLiteral("Drawing's"));
  CHECK(own.at(1).first == QStringLiteral("decimal"));
  CHECK(own.last().first == QStringLiteral("ft"));
  const auto alternate = dimensionDisplayChoices(false);
  CHECK(alternate.size() == 7);
  CHECK(alternate.first().first == QStringLiteral("fractional_inches"));
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("length_display"), QStringLiteral("mm"));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_annotation"));
  CHECK(command.value(QStringLiteral("format")).toObject().value(QStringLiteral("length_display")).toString() ==
        QStringLiteral("mm"));
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("length_display"), QString());
  CHECK(command.value(QStringLiteral("format")).toObject().value(QStringLiteral("length_display")).isNull());
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("alternate_units"), QStringLiteral("in"));
  CHECK(command.value(QStringLiteral("format")).toObject().value(QStringLiteral("alternate_units")).toString() ==
        QStringLiteral("in"));
  CHECK(annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("alternate_units"), QStringLiteral("decimal")).isEmpty());
  // Off is kept apart from the drawing's (mitcad#8119), which has a choice
  // of its own.
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("alternate_units"), QStringLiteral("off"));
  CHECK(command.value(QStringLiteral("format")).toObject().value(QStringLiteral("alternate_units")).toString() ==
        QStringLiteral("off"));
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("alternate_units"), QString());
  CHECK(command.value(QStringLiteral("format")).toObject().value(QStringLiteral("alternate_units")).isNull());
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("alternate_units"), QStringLiteral("in"));
  CHECK(command.value(QStringLiteral("alternate_units")).toString() == QStringLiteral("in"));
  // A note's width and alignment: blank is its own width and Auto.
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("text_width"), QStringLiteral("60"));
  CHECK(command.value(QStringLiteral("text_width")).toDouble() == 60.0);
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("text_width"), QString());
  CHECK(command.contains(QStringLiteral("text_width")) && command.value(QStringLiteral("text_width")).isNull());
  CHECK(annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("text_width"), QStringLiteral("2")).isEmpty());
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("text_align"), QStringLiteral("center"));
  CHECK(command.value(QStringLiteral("text_align")).toString() == QStringLiteral("center"));
  CHECK(annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("length_display"), QStringLiteral("yd")).isEmpty());
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("fraction_precision"), QStringLiteral("32"));
  CHECK(command.value(QStringLiteral("format")).toObject().value(QStringLiteral("fraction_precision")).toInt() == 32);
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("fraction_precision"), QString());
  CHECK(command.value(QStringLiteral("format")).toObject().value(QStringLiteral("fraction_precision")).isNull());
  CHECK(annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("fraction_precision"), QStringLiteral("3")).isEmpty());

  // The scale choices: the architectural ones only on an inch or foot sheet,
  // after ISO 5455's ratios.
  const auto metric = scaleChoices(false);
  const auto imperial = scaleChoices(false, true);
  CHECK(metric.size() == 11);
  CHECK(imperial.size() == 22);
  CHECK(imperial.at(11) == qMakePair(QStringLiteral("3\" = 1'-0\""), QStringLiteral("3\" = 1'")));
  CHECK(imperial.at(14) == qMakePair(QStringLiteral("3/4\" = 1'-0\""), QStringLiteral("3/4\" = 1'")));
  CHECK(imperial.last() == qMakePair(QStringLiteral("1/16\" = 1'-0\""), QStringLiteral("1/16\" = 1'")));
  // Each chosen by its label or value, and each reading as itself.
  for (const auto& [value, label] : architecturalScaleChoices()) {
    CHECK(scaleEntry(label, imperial) == value);
    CHECK(scaleEntry(value, imperial) == value);
    QString normalized;
    CHECK(scaleRatio(value, &normalized).has_value());
    CHECK(normalized == value);
  }
  // Typed: fractions, mixed numbers and decimals, as the model takes them.
  EXPECT_SCALE("3/4\" = 1'", 1.0 / 16.0, "3/4\" = 1'-0\"");
  EXPECT_SCALE("5/8\" = 1'", 1.0 / 19.2, "5/8\" = 1'-0\"");
  EXPECT_SCALE("5/8\"=1'-0\"", 1.0 / 19.2, "5/8\" = 1'-0\"");
  EXPECT_SCALE("1 1/2\" = 1' 0\"", 1.0 / 8.0, "1 1/2\" = 1'-0\"");
  EXPECT_SCALE("1-1/2\" = 1'", 1.0 / 8.0, "1 1/2\" = 1'-0\"");
  EXPECT_SCALE("0,75\" = 1'", 1.0 / 16.0, "3/4\" = 1'-0\"");
  EXPECT_SCALE("1\" = 10'", 1.0 / 120.0, "1\" = 10'-0\"");
  CHECK(scaleEntry(QStringLiteral("5/8\" = 1'"), metric) == QStringLiteral("5/8\" = 1'-0\""));
  for (const char* bad : {"3/4 = 1", "3/4\" = 1", "-3/4\" = 1'", "0\" = 1'", "3/4\" = 0'", "x\" = 1'", "= 1'"}) {
    CHECK(!scaleRatio(QString::fromUtf8(bad)));
  }
  return failures;
}

MITCAD_UNIT_TEST(drawingFractionsTests);
