// SPDX-License-Identifier: MIT
// The chart of a study's result along a path and the path in the view
// (mitcad#8145, app/command-notes/simulate-airflow-curves.md), from a
// `simulation_path_curve` answer: one for External Flow Results, Results and
// the report. Plain Qt Core, read by the unit tests simulation_results and
// flow_study; the panels' Path row is in PickedProbes.hpp.
#pragma once

#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QPointF>
#include <QString>

#include "../framework/NoteChart.hpp"
#include "FlowScene.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// A chart under its words: what the curves' lowest and highest values are, or
// in one line why there is none.
struct ResultCurve {
  QString text;
  NoteChart chart;
};

// A curve's points; null is no value, where the curve breaks.
std::vector<QPointF> curvePoints(const QJsonArray& across, const QJsonArray& up);

// "Lowest -12 MPa, highest 40 MPa".
QString lowestAndHighest(const QString& low, const QString& high);

// The result `name` over the distance along the path, with its signs, in the
// units it is shown in (one without a name has none); `nothing` is said where
// the path has no value at all. Empty for a study without results.
ResultCurve pathCurve(const QJsonObject& answer, const QString& name, const QuantityUnit& unit,
                      const QuantityUnit& length, const QString& nothing);

// The path drawn in the scene with its start marked, on the deformed shape
// where the answer has it so; nothing without a path.
void markPath(FlowScene& scene, const QJsonObject& answer);

// Whether the quantity is one of two bodies in contact (its pressure, gap and
// sliding): it is on their faces only, and no probe or path has a value of it.
bool isContactQuantity(const QString& quantity);

} // namespace mitcad::simulate
