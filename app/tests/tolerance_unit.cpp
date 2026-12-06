// SPDX-License-Identifier: MIT
// A drawing dimension's tolerance in the sheet's length unit (mitcad#3420):
// the Annotation Tolerance dialog's fields in each unit (decimals, step,
// the value a new type starts from), a typed ±0.005 in stored as 0.127 mm
// and shown again as 0.005 in, unequal signed deviations both ways, a
// metric sheet as before, a value merely opened and accepted kept to the
// last digit, and a stored tolerance shown in another unit at its size.
#include "UnitTests.hpp"
#include "view/ToleranceUnit.hpp"

#include <cmath>
#include <cstdio>
#include <optional>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "tolerance_unit.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::ToleranceUnit;
using mitcad::toleranceKept;
using mitcad::toleranceMillimetres;
using mitcad::toleranceShown;
using mitcad::toleranceUnit;

// Each unit's fields; millimetres as before for mm, an empty text (no
// sheet unit given: the 3D annotations) and a unit the table lacks.
void fieldTests() {
  for (const char* symbol : {"", "mm", "km", "furlong"}) {
    const ToleranceUnit mm = toleranceUnit(QString::fromLatin1(symbol));
    CHECK(mm.symbol == QStringLiteral("mm"));
    CHECK(mm.size == 1.0);
    CHECK(mm.decimals == 4);
    CHECK(mm.step == 0.01);
    CHECK(mm.start == 0.1);
  }
  const ToleranceUnit inch = toleranceUnit(QStringLiteral("in"));
  CHECK(inch.symbol == QStringLiteral("in"));
  CHECK(inch.size == 25.4);
  CHECK(inch.decimals == 6); // 0.0001 in tolerances and finer
  CHECK(std::abs(inch.step - 0.001) < 1e-15);
  CHECK(std::abs(inch.start - 0.01) < 1e-15);
  CHECK(toleranceUnit(QStringLiteral("cm")).decimals == 5);
  CHECK(toleranceUnit(QStringLiteral("m")).decimals == 7);
  CHECK(toleranceUnit(QStringLiteral("um")).decimals == 1);
  CHECK(toleranceUnit(QStringLiteral("ft")).decimals == 7);
  CHECK(toleranceUnit(QStringLiteral("mil")).decimals == 3);
  CHECK(std::abs(toleranceUnit(QStringLiteral("mil")).step - 1.0) < 1e-12);
  CHECK(std::abs(toleranceUnit(QStringLiteral("um")).start - 100.0) < 1e-9);
}

// On an inch sheet (its own Units or the design's: the same unit reaches
// the dialog): ±0.005 in typed is 0.127 mm, shown again as 0.005 in.
void inchTests() {
  const ToleranceUnit inch = toleranceUnit(QStringLiteral("in"));
  CHECK(toleranceMillimetres(0.005, inch) == 0.127);
  CHECK(toleranceShown(0.127, inch) == 0.005);
  // Deviations (and Limits without a value, typed as deviations) +0.002
  // and -0.001 in, the signs kept, both ways.
  CHECK(toleranceMillimetres(0.002, inch) == 0.0508);
  CHECK(toleranceMillimetres(-0.001, inch) == -0.0254);
  CHECK(toleranceShown(0.0508, inch) == 0.002);
  CHECK(toleranceShown(-0.0254, inch) == -0.001);
  // A very small value shown as 0, not -0.
  CHECK(toleranceShown(-0.0000001, inch) == 0.0);
  CHECK(!std::signbit(toleranceShown(-0.0000001, inch)));
}

// A metric sheet: the typed millimetres stored as they are.
void metricTests() {
  const ToleranceUnit mm = toleranceUnit(QStringLiteral("mm"));
  CHECK(toleranceMillimetres(0.1, mm) == 0.1);
  CHECK(toleranceMillimetres(-0.05, mm) == -0.05);
  CHECK(toleranceShown(0.1, mm) == 0.1);
  CHECK(toleranceShown(0.12345678, mm) == 0.1235);
  const ToleranceUnit cm = toleranceUnit(QStringLiteral("cm"));
  CHECK(toleranceMillimetres(0.01, cm) == 0.1);
  CHECK(toleranceShown(0.1, cm) == 0.01);
}

// Opened and accepted: a field still showing what it was given gives the
// stored value back (0.1 mm on an inch sheet is 0.003937 in on the field,
// still 0.1 mm); a changed field its typed value.
void keptTests() {
  const ToleranceUnit inch = toleranceUnit(QStringLiteral("in"));
  const double shown = toleranceShown(0.1, inch);
  CHECK(shown == 0.003937);
  CHECK(toleranceKept(shown, shown, 0.1, inch) == 0.1);
  CHECK(toleranceKept(0.004, shown, 0.1, inch) == 0.1016);
  CHECK(toleranceKept(0.005, 0.0, std::nullopt, inch) == 0.127);
  const ToleranceUnit mm = toleranceUnit(QString());
  CHECK(toleranceKept(0.1235, 0.1235, 0.12345678, mm) == 0.12345678);
  CHECK(toleranceKept(0.2, 0.1235, 0.12345678, mm) == 0.2);
}

// The sheet's Units changed: the stored tolerance (mm) is shown in the new
// unit at the same size, and nothing is stored again until a field is
// changed.
void unitChangeTests() {
  const double stored = 0.127;
  CHECK(toleranceShown(stored, toleranceUnit(QStringLiteral("mm"))) == 0.127);
  CHECK(toleranceShown(stored, toleranceUnit(QStringLiteral("in"))) == 0.005);
  CHECK(toleranceShown(stored, toleranceUnit(QStringLiteral("mil"))) == 5.0);
  CHECK(toleranceShown(stored, toleranceUnit(QStringLiteral("um"))) == 127.0);
  for (const char* symbol : {"mm", "in", "mil", "um", "cm"}) {
    const ToleranceUnit unit = toleranceUnit(QString::fromLatin1(symbol));
    const double shown = toleranceShown(stored, unit);
    CHECK(toleranceKept(shown, shown, stored, unit) == stored);
    CHECK(std::abs(toleranceMillimetres(shown, unit) - stored) < 1e-9);
  }
}

} // namespace

int toleranceUnitTests() {
  fieldTests();
  inchTests();
  metricTests();
  keptTests();
  unitChangeTests();
  return failures;
}
MITCAD_UNIT_TEST(toleranceUnitTests);
