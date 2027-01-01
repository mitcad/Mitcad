// SPDX-License-Identifier: MIT
#pragma once

// The length unit a drawing dimension's tolerance is typed in (mitcad#3420,
// app/COMMANDS.md "Drawing tolerances in the sheet's unit"): the Annotation
// Tolerance dialog shows a linear, radius, diameter or ordinate
// dimension's Value, Upper deviation and Lower deviation in the sheet's
// length unit (the design's when the sheet's Units is The Design's), while
// the model keeps the tolerance in mm as before. An annotation in the 3D
// view takes the design's length unit (mitcad#8189). Plain Qt Core, without
// widgets, so that it is unit tested (app/tests/tolerance_unit.cpp).

#include <optional>

#include <QJsonObject>
#include <QString>

namespace mitcad {

// A unit's fields: its symbol ("in"), its size in mm, the decimals that
// resolve a small tolerance (4 in mm, 0.0001 mm, as before; 6 in inches,
// 0.000001 in), the arrows' step (0.01 mm, 0.001 in) and the value a newly
// chosen tolerance type starts from (0.1 mm, 0.01 in).
struct ToleranceUnit {
  QString symbol = QStringLiteral("mm");
  double size = 1.0;
  int decimals = 4;
  double step = 0.01;
  double start = 0.1;
};

// The fields of a length unit of framework/LengthUnits' table (mm, cm, m,
// um, in, ft, mil, yd); millimetres for an empty or any other text.
ToleranceUnit toleranceUnit(const QString& symbol);

// A stored length (mm) as the unit's field shows it, rounded to its
// decimals: 0.127 mm is 0.005 in.
double toleranceShown(double millimetres, const ToleranceUnit& unit);

// A value typed in the unit in mm, to a nanometre so that a typed 0.005 in
// is 0.127 mm (not 0.12700000000000003); a value in mm as it is typed.
double toleranceMillimetres(double typed, const ToleranceUnit& unit);

// A field's value back in mm: the `stored` length as it was when the field
// still shows what it showed when it was given that length (`shown`), so
// that a tolerance merely opened and accepted keeps every digit (0.1 mm is
// 0.003937 in on the field, still 0.1 mm, not 0.0999998); else the typed
// value in mm.
double toleranceKept(double typed, double shown, std::optional<double> stored, const ToleranceUnit& unit);

// A length's tolerance in words, in the unit (mitcad#8219: a hole's diameter
// in its panel): "±0.005 in", "+0.1/-0.05 mm" (deviations, and limits, which
// are kept as deviations), "H7"; empty for none.
QString toleranceWords(const QJsonObject& tolerance, const ToleranceUnit& unit);

} // namespace mitcad
