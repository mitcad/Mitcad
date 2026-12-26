// SPDX-License-Identifier: MIT
// What Force's and Pressure's panels take besides the whole faces
// (mitcad#6151, app/COMMANDS.md "The Simulate workspace: elastic supports,
// point masses, liquids and areas"): an Area, profiles of a sketch lying on
// the face, and a liquid's pressure growing with the depth. The panels'
// other inputs are in MainWindowSimulate.cpp, Elastic Support and Point Mass
// in MainWindowSimulateConditions.cpp.
#pragma once

#include <functional>

#include <QJsonObject>
#include <QString>
#include <QVector>

#include "../framework/Command.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// Whether a support's or load's type takes an area.
bool takesArea(const QString& type);

// Area: profiles of one sketch, none for the whole faces. The load edited
// may have the outline of a sketch that is gone instead (mitcad#6653): a
// note says so, and it stays until profiles are picked or it is cleared.
QVector<InputDef> areaInputs();
void loadArea(const QJsonObject& item, CommandState& state);
void putArea(const CommandState& state, QJsonObject& item);

// Pressure's rows: Distribution, the pressure (on a liquid's surface), and
// the liquid's density and surface. `units` gives the design's now.
QVector<InputDef> pressureInputs(const std::function<Units()>& units);
void loadPressure(const QJsonObject& item, CommandState& state, const CommandContext& context, const Units& units);
void putPressure(const CommandState& state, QJsonObject& item, const Units& units);

// Why Force's or Pressure's panel cannot be accepted yet, if it cannot.
Built areaBuilt(const QString& type, const CommandState& state);

} // namespace mitcad::simulate
