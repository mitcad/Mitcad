// SPDX-License-Identifier: MIT
// What a shop can cut and bend, as the Sheet Rules panel's Manufacturing
// limits section shows it (mitcad#7292; reference/sheet-metal.md, "Limits
// for the Manufacturing Check"): how far a hole stays from a bend and from
// an edge, the smallest hole and web, each a multiple of the thickness or a
// length, and the machines' largest blank and longest bend. The model's
// `manufacturing` of a `sheet_rules` definition; what is left at its
// default is not written.
#pragma once

#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

#include "CommandSupport.hpp"

namespace mitcad::cmd {

// One of the four sizes: its field in the definition, its label and its
// default in thicknesses.
struct SheetLimitSize {
  const char* field;
  const char* label;   // translated in the context QObject
  const char* tooltip; // likewise
  double times;
};
const QVector<SheetLimitSize>& sheetLimitSizes();

// The section's inputs, folded when the panel opens.
QVector<InputDef> sheetLimitInputs();
// Puts what the inputs give into a definition.
void writeSheetLimits(const CommandState& state, QJsonObject& rules);
// The inputs from a definition; the defaults where it gives nothing.
void loadSheetLimits(const QJsonObject& rules, CommandState& state, const CommandContext& context);
// The inputs' ids: the values', then the choices'.
QStringList sheetLimitValueInputs();
QStringList sheetLimitChoiceInputs();
// Whether the inputs have other values than `rules`, in millimetres.
bool sheetLimitsDiffer(const CommandState& state, const QJsonObject& rules);
// The lengths of `limits` in millimetres as texts (rulesAsTexts).
QJsonObject sheetLimitsAsTexts(const QJsonObject& limits);

} // namespace mitcad::cmd
