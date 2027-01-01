// SPDX-License-Identifier: MIT
// What the propeller studies', the wind turbine studies' and the fan studies'
// panels share (mitcad#6074, mitcad#8139, mitcad#8138): the rows of an operating point (the rotation
// speed, the speed of the air, the air itself, the blades as read with their
// sections, what sets the reading right), its values in the model's units, a
// section drawn on the blade, and a wind turbine's wind and direction of
// rotation in the view. MainWindow's members that belong to them
// (readRotorBlades, rotorAxis, acceptRotorPoint, readRotorField) are in
// RotorPanels.cpp too.
#pragma once

#include <functional>
#include <vector>

#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include "../framework/Command.hpp"
#include "FlowScene.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// The design's units when a row is drawn.
using RotorUnits = std::function<Units()>;

FlowPoint3 flowPoint(const QJsonValue& value);
double along(const FlowPoint3& a, const FlowPoint3& b);
FlowPoint3 moved(const FlowPoint3& from, const FlowPoint3& way, double by);

// The blades as last read into the panel (MainWindow::readRotorBlades): the
// simulation_blade answer; empty when they could not be read.
QJsonObject rotorBlades(const CommandState& state);

// "rotation_speed", in rpm.
InputDef rotationSpeedInput(const QString& tooltip);
// A number in one of flowUnit's units: `label` with it in brackets.
InputDef rotorValueInput(const QString& id, const QString& label, const QString& unit, const QString& start,
                         const RotorUnits& units);
// "height" and "temperature", under the heading Air.
std::vector<InputDef> rotorAirInputs(const RotorUnits& units);
// "blades", the blades as read: their count, the diameter, where they begin,
// `direction`'s line and what the user should check.
InputDef rotorBladesNote(const RotorUnits& units, std::function<QString(const QJsonObject& blades)> direction);
// "section", the list of sections read, one of them chosen.
InputDef rotorSectionInput(const RotorUnits& units);
// "reverse" and "blade_start".
InputDef rotorReverseInput();
InputDef rotorBladeStartInput(const RotorUnits& units);

// Fills the rows from the study's operating point; `speed` is its speed of
// the air ("flight_speed", "wind_speed").
void putRotorPoint(CommandState& state, const QJsonObject& point, const QString& speed, const Units& units);
// The rows in the model's units, the axis left out.
QJsonObject rotorPoint(const CommandState& state, const QString& speed, const Units& units);

// The section of a station read, drawn on the first blade, and the legend
// that tells it; nothing for an empty station.
void addRotorSection(ResultsMesh& mesh, const QJsonObject& station, const Units& units);

// A wind turbine's wind, an arrow that ends before the rotor, and its
// direction of rotation, a piece of a circle outside the tips with an arrow
// at its end. `rotor` has `axis`, `wind_direction`, `rotation` and
// `diameter`, as the model gives them; `points` lie on the rotor, mm.
void addWind(FlowScene& scene, const QJsonObject& rotor, const std::vector<FlowPoint3>& points, const QString& wind,
             const QString& rotation);

} // namespace mitcad::simulate
