// SPDX-License-Identifier: MIT
// Sketch length decimal places (mitcad#3401). The readouts' texts
// (sketch/SketchLengthText.hpp): lengths rounded after the conversion to
// the unit with exactly the places asked for (12.3456 and 12.3457 apart at
// four, 12 as 12.0000), angles in degrees with four, never "-0.0000", and
// the exact text an editor sends for a rounded value left unchanged (every
// digit, no exponent). The Units dialog (browser/UnitsDialog): Design
// length unit with Sketch length decimal places beside it, each unit's
// places kept while another is chosen and shown again when it is chosen
// back, four for a unit without a choice, and only the changed places
// sent. Beside them (mitcad#3618): Trim trailing zeros from sketch
// lengths, Sketch angle decimal places and Trim trailing zeros from sketch
// angles, as the design has them, at least one place while trimmed. On
// Qt's offscreen platform.
#include "UnitTests.hpp"
#include "browser/UnitsDialog.hpp"
#include "sketch/SketchLengthText.hpp"

#include <cmath>
#include <cstdio>

#include <QCheckBox>
#include <QComboBox>
#include <QHash>
#include <QSpinBox>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_length_decimals.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;

void textTests() {
  using namespace mitcad::sketch;
  // Four places tell 12.3456 and 12.3457 apart; whole lengths keep their
  // zeros.
  CHECK(lengthText(12.3456, 1.0, 4) == QStringLiteral("12.3456"));
  CHECK(lengthText(12.3457, 1.0, 4) == QStringLiteral("12.3457"));
  CHECK(lengthText(12.0, 1.0, 4) == QStringLiteral("12.0000"));
  CHECK(lengthText(12.0, 1.0, 0) == QStringLiteral("12"));
  CHECK(lengthText(12.3456789, 1.0, 12) == QStringLiteral("12.345678900000"));
  // Places beyond the range are held to it.
  CHECK(lengthText(1.0, 1.0, -3) == QStringLiteral("1"));
  CHECK(lengthText(1.0, 1.0, 20) == QStringLiteral("1.000000000000"));
  // Rounded after the conversion: 12.3456 mm in inches, 1 in in mm.
  CHECK(lengthText(12.3456, 25.4, 4) == QStringLiteral("0.4860"));
  CHECK(lengthText(12.3456, 25.4, 6) == QStringLiteral("0.486047"));
  CHECK(lengthText(25.4, 25.4, 4) == QStringLiteral("1.0000"));
  CHECK(lengthText(12.3456, 1000.0, 4) == QStringLiteral("0.0123"));
  // No negative zero at the places shown; a real negative keeps its sign.
  CHECK(lengthText(-0.00004, 1.0, 4) == QStringLiteral("0.0000"));
  CHECK(lengthText(-0.4, 1.0, 0) == QStringLiteral("0"));
  CHECK(lengthText(-0.00006, 1.0, 4) == QStringLiteral("-0.0001"));
  CHECK(lengthText(-12.5, 1.0, 2) == QStringLiteral("-12.50"));
  // Angles: degrees with four places.
  CHECK(angleNumberText(kPi / 2.0) == QStringLiteral("90.0000"));
  CHECK(angleNumberText(std::atan2(1.0, 2.0)) == QStringLiteral("26.5651"));
  CHECK(angleNumberText(-1e-9) == QStringLiteral("0.0000"));
  // The exact text: every digit, as few as read back the same, no
  // exponent.
  CHECK(exactText(12.345678901234) == QStringLiteral("12.345678901234"));
  CHECK(exactText(20.0) == QStringLiteral("20"));
  CHECK(exactText(0.0) == QStringLiteral("0"));
  CHECK(exactText(-0.0) == QStringLiteral("0"));
  CHECK(exactText(0.00001) == QStringLiteral("0.00001"));
  CHECK(exactText(12.3456 / 25.4).toDouble() == 12.3456 / 25.4);
}

void dialogTests() {
  using mitcad::UnitsDialog;
  const QStringList units{QStringLiteral("mm"), QStringLiteral("cm"), QStringLiteral("m"), QStringLiteral("in"),
                          QStringLiteral("ft")};
  // A design in inches with 6 places for inches and 3 for millimetres;
  // the others have none of their own.
  const QHash<QString, int> saved{{QStringLiteral("in"), 6}, {QStringLiteral("mm"), 3}};
  UnitsDialog dialog(nullptr, units, QStringLiteral("in"), saved);
  CHECK(dialog.windowTitle() == QStringLiteral("Units"));
  CHECK(dialog.unit() == QStringLiteral("in"));
  CHECK(dialog.decimals() == 6);
  CHECK(dialog.decimalsBox()->minimum() == 0 && dialog.decimalsBox()->maximum() == 12);
  CHECK(dialog.decimalsBox()->objectName() == QStringLiteral("unitsSketchDecimals"));
  CHECK(dialog.unitBox()->objectName() == QStringLiteral("unitsLength"));
  CHECK(dialog.unitBox()->count() == 5);
  CHECK(dialog.changedDecimals().isEmpty());

  // Another unit shows its own places, four without a choice.
  dialog.unitBox()->setCurrentText(QStringLiteral("mm"));
  CHECK(dialog.decimals() == 3);
  dialog.unitBox()->setCurrentText(QStringLiteral("cm"));
  CHECK(dialog.decimals() == 4);
  CHECK(dialog.changedDecimals().isEmpty());

  // Places set for a unit stay with it while another is chosen.
  dialog.unitBox()->setCurrentText(QStringLiteral("mm"));
  dialog.decimalsBox()->setValue(5);
  dialog.unitBox()->setCurrentText(QStringLiteral("m"));
  CHECK(dialog.decimals() == 4);
  dialog.decimalsBox()->setValue(2);
  dialog.unitBox()->setCurrentText(QStringLiteral("in"));
  CHECK(dialog.decimals() == 6);
  dialog.unitBox()->setCurrentText(QStringLiteral("mm"));
  CHECK(dialog.decimals() == 5);
  const QHash<QString, int> changed = dialog.changedDecimals();
  CHECK(changed.size() == 2 && changed.value(QStringLiteral("mm")) == 5 && changed.value(QStringLiteral("m")) == 2);
  const QHash<QString, int> all = dialog.decimalsByUnit();
  CHECK(all.value(QStringLiteral("in")) == 6 && all.value(QStringLiteral("cm")) == 4 &&
        all.value(QStringLiteral("ft")) == 4);

  // Set back to what it opened with: no change to send.
  dialog.decimalsBox()->setValue(3);
  dialog.unitBox()->setCurrentText(QStringLiteral("m"));
  dialog.decimalsBox()->setValue(4);
  CHECK(dialog.changedDecimals().isEmpty());

  // A design saved before (no places in the answer): four everywhere.
  UnitsDialog older(nullptr, units, QStringLiteral("mm"), {});
  CHECK(older.unit() == QStringLiteral("mm") && older.decimals() == 4);
  older.unitBox()->setCurrentText(QStringLiteral("ft"));
  CHECK(older.decimals() == 4);
  // ... with fixed places, four for angles (mitcad#3618).
  CHECK(!older.lengthTrim() && !older.angleTrim() && older.angleDecimals() == 4);
  CHECK(older.angleDecimalsBox()->minimum() == 0 && older.angleDecimalsBox()->maximum() == 12);
  CHECK(older.lengthTrimBox()->objectName() == QStringLiteral("unitsTrimLengths"));
  CHECK(older.angleDecimalsBox()->objectName() == QStringLiteral("unitsAngleDecimals"));
  CHECK(older.angleTrimBox()->objectName() == QStringLiteral("unitsTrimAngles"));
}

void numbersDialogTests() {
  using mitcad::UnitsDialog;
  const QStringList units{QStringLiteral("mm"), QStringLiteral("cm"), QStringLiteral("m"), QStringLiteral("in"),
                          QStringLiteral("ft")};
  // A design with two trimmed places for mm and angles (mitcad#3618).
  UnitsDialog dialog(nullptr, units, QStringLiteral("mm"), {{QStringLiteral("mm"), 2}}, QStringLiteral("decimal"),
                     true, 2, true);
  CHECK(dialog.decimals() == 2 && dialog.lengthTrim());
  CHECK(dialog.angleDecimals() == 2 && dialog.angleTrim());
  // Trimmed: at least one place.
  CHECK(dialog.decimalsBox()->minimum() == 1 && dialog.angleDecimalsBox()->minimum() == 1);
  CHECK(dialog.changedDecimals().isEmpty());
  // Trimming off allows none; the places stay.
  dialog.lengthTrimBox()->setChecked(false);
  dialog.angleTrimBox()->setChecked(false);
  CHECK(dialog.decimalsBox()->minimum() == 0 && dialog.angleDecimalsBox()->minimum() == 0);
  CHECK(!dialog.lengthTrim() && !dialog.angleTrim());
  dialog.decimalsBox()->setValue(0);
  dialog.angleDecimalsBox()->setValue(0);
  CHECK(dialog.angleDecimals() == 0);
  // On again: held to one place, which is what OK sends.
  dialog.lengthTrimBox()->setChecked(true);
  dialog.angleTrimBox()->setChecked(true);
  CHECK(dialog.decimals() == 1 && dialog.angleDecimals() == 1);
  CHECK(dialog.changedDecimals().value(QStringLiteral("mm")) == 1);
  // A unit with no places of its own still shows four.
  dialog.unitBox()->setCurrentText(QStringLiteral("in"));
  CHECK(dialog.decimals() == 4);
  // A saved zero shown while trimming: one, and sent as a change.
  UnitsDialog zero(nullptr, units, QStringLiteral("mm"), {{QStringLiteral("mm"), 0}}, QStringLiteral("decimal"), true);
  CHECK(zero.decimals() == 1);
  CHECK(zero.changedDecimals().value(QStringLiteral("mm")) == 1);
}

} // namespace

int sketchLengthDecimalsTests() {
  textTests();
  dialogTests();
  numbersDialogTests();
  return failures;
}

MITCAD_UNIT_TEST(sketchLengthDecimalsTests);
