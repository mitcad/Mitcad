// SPDX-License-Identifier: MIT
#pragma once

// The Tolerance Stack panel's result (mitcad#7237,
// app/command-notes/tolerance-stack.md): the model's `tolerance_stack`
// answer (reference/construction-measure.md, "Tolerance stack") as the
// panel's rows, the arrows of the chain over the view, the warnings, and the
// tables that are copied, saved as CSV and printed. Plain Qt Core and OCCT
// shapes: the command (ToleranceStack.cpp) and the unit test share it.

#include <QJsonObject>
#include <QString>
#include <QVector>

#include "../build/ListTables.hpp"
#include "../framework/Command.hpp"
#include "../framework/LengthUnits.hpp"

namespace mitcad {

// What the panel calls a row: its name or what it was picked from, else
// "Dimension 3" by its place in the chain (`index` from 0).
QString stackRowTitle(const QString& name, int index);

// A share as a percentage a person reads: "37.5 %", "0.0092 %".
QString stackPercent(double share);

// The panel's result of the model's answer, lengths in the design's unit.
// A row that cannot be calculated is the result's error, and so is what
// keeps the whole stack from it; rows without a tolerance, and dimensions
// that do not add up to the gap, are warnings. The shape has each row's
// arrow along the stack's direction, side by side, and the gap as a
// dimension line; a row of the result draws its own stronger.
Inspection toleranceStackInspection(const QJsonObject& answer, const LengthFormat& format);

// The stack as tables: its dimensions, the gap by each method, and what
// they were calculated from. Lengths are numbers in the unit the column's
// title names.
QVector<build::ListTable> toleranceStackTables(const QJsonObject& answer, const QString& unit);

} // namespace mitcad
