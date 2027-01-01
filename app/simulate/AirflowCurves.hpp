// SPDX-License-Identifier: MIT
// What the External Flow Results panel draws beside the study's colors, without
// a window (mitcad#8145, app/command-notes/simulate-airflow-curves.md): the
// streamlines' look from the panel's choices, and the charts of the pressure
// around a section (`simulation_section_curve`) and of a result along a path
// (`simulation_path_curve`). Plain Qt Core, read by the unit test flow_study.
#pragma once

#include <QJsonObject>
#include <QString>

#include "FlowScene.hpp"
#include "PathCurve.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// Thickness (pixels), Opacity (percent) and Arrows of the panel's display; what
// it does not have is as the lines were always drawn.
FlowLineLook airflowLineLook(const QJsonObject& display);

// The pressure coefficient around the bodies a section cuts, over the place
// along the flow from a body's front (0) to its end (1), negative values on
// top. Two curves a body, for its two sides; those of the first three bodies.
ResultCurve airflowSectionCurve(const QJsonObject& answer);

// The shown result over the distance along the path, in the design's units
// (PathCurve.hpp).
ResultCurve airflowPathCurve(const QJsonObject& answer, const Units& units);

} // namespace mitcad::simulate
