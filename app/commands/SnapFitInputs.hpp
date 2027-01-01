// SPDX-License-Identifier: MIT
// The Snap Fit's inputs in the Plastic Feature panel (mitcad#6982, GitHub
// mitcad/Mitcad#1963; app/command-notes/snap-fit.md): the points clicked on
// a body's faces, a snap fit each; the handle that slides the last of them
// over its face; the catch square to the wall beside the point; the window
// in a mating body.
#pragma once

#include <optional>
#include <vector>

#include <QJsonObject>
#include <QVector>

#include <gp_Trsf.hxx>

#include "../framework/Command.hpp"

namespace mitcad::cmd::snapfit {

// The faces the snap fits stand on, a point for each click.
InputDef facesInput();
// The inputs without a row of their own that the handle in the view drags.
QVector<InputDef> slideInputs();
// Point X, Y or Z was typed: the handle goes there.
void pointTyped(CommandState& state, const CommandContext& context);
// Catch Toward with the face it is square to, Flip and Other Side.
QVector<InputDef> catchInputs(const QVector<QPair<QString, QString>>& directions);
// Mating Body, Mating Face, the window's depth and its clearance, with
// their figure.
QVector<InputDef> matingInputs();

// The panel's type was chosen: the face picked goes over to the snap fit's
// faces, or back.
void typeChosen(CommandState& state, const CommandContext& context);

// A snap_fit definition for each point, `sizes` (the values and the rule)
// in each.
Built build(const CommandState& state, const QJsonObject& sizes);
void load(const QJsonObject& feature, CommandState& state, const CommandContext& context);
// The timeline rolled back to the edited feature (CommandDef::rolledBack):
// the loaded point's face read again where the feature finds it.
void rolledBack(CommandState& state, const CommandContext& context);
bool canEdit(const QJsonObject& feature, const CommandContext& context);
// What OK adds when there are several points; else empty.
QString note(const CommandState& state);
// Each point's marker while there are several.
std::vector<PreviewMarker> markers(const CommandState& state, const CommandContext& context);
// Where the snap fits' component is seen in the design.
std::optional<gp_Trsf> seenAt(const CommandState& state, const CommandContext& context);

} // namespace mitcad::cmd::snapfit
