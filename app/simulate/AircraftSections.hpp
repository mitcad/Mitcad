// SPDX-License-Identifier: MIT
// The sections MitCad read off an aircraft's wing, tailplane and fin
// (mitcad#6073, the answer of `simulation_surfaces`) as lines in the design,
// for the Surfaces panel's picture: every section's outline where it was
// cut, the chosen one marked with its chord and twist. Plain Qt Core, read
// by the unit test aero_results.
#pragma once

#include <QJsonObject>
#include <QString>

#include "FlowScene.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// A length read off the aircraft: "163.5 mm".
QString aircraftLength(double mm, int decimals, const Units& units);
// Where a section is, `at` from 0 at the root to 1 at the tip: "50 % of the
// way out".
QString sectionPlace(double at);

// `surface` and `at` (0 at the root to 1 at the tip) choose the section that
// is marked; none when the surface is not in the answer.
FlowScene sectionScene(const QJsonObject& read, const QString& surface, double at, const Units& units);

} // namespace mitcad::simulate
