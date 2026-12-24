// SPDX-License-Identifier: MIT
// Nonlinear results in the Simulate workspace (mitcad#3279, app/COMMANDS.md "The
// Simulate workspace"): a load step's label as the Results panel's Load Step
// choice shows it, the convergence history and the load–displacement curve
// at a point as the panels' lines, the log line of a solve, and the load
// steps shown one after another (the animation over the steps). Also
// (mitcad#3354) the load–displacement curve as Load–Displacement's chart
// and the Results panel's line of the tensile strength against the largest
// stress, which any stress study's results have. Plain Qt Core; the window
// drives the animation with a timer and shows each frame through the
// results overlay.
#pragma once

#include "../framework/NoteChart.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"

#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad::simulate {

// A load factor as a percentage with at most two decimals: "75 %",
// "82.5 %".
QString percentText(double factor);

// "Step 3: 75 %": one of the `nonlinear.steps` the results queries answer
// with. Empty for an entry without a name.
QString stepLabel(const QJsonObject& step);

// The convergence history of the results' `nonlinear` part, one line per
// load increment tried, oldest first: "0 % to 25 %: 3 iterations,
// residuals 1, 0.0123, 2.1e-05, 3.4e-11" or "75 % to 100 %: did not
// converge, residuals 1, 3.2, 41".
QStringList convergenceLines(const QJsonObject& nonlinear);

// The load–displacement curve a probe answers with (`probe.curve`), one
// line per step: "75 %: 0.112 mm", the displacement's size in `length`.
QStringList curveLines(const QJsonArray& curve, const QuantityUnit& length);

// The same curve as Load–Displacement's chart (mitcad#3354): the
// displacement's size in `length` along, the share of the load in % up,
// from the unloaded start (0, 0) through every step. Empty without steps.
NoteChart curveChart(const QJsonArray& curve, const QuantityUnit& length);

// The tensile strength against a load case's largest stress (mitcad#3354;
// a case of the results queries, its stresses in MPa shown in `stress`):
// "Largest von Mises stress 264.7 MPa: 66.2 % of the tensile strength there
// (400 MPa)" and "Lowest tensile strength over the stress: 1.51", each
// when the case gives it. Empty when it gives neither (no material of its
// bodies has a tensile strength, a mode shape's relative stresses).
QStringList strengthLines(const QJsonObject& resultsCase, const QuantityUnit& stress);

// "Simulation steps of Bar: 4 kept to 100 %, completed" or "...: 3 kept
// to 60 %, stopped: <why>": the log line the UI tests read.
QString stepsLog(const QString& study, const QJsonObject& nonlinear);

// The load steps shown one after another, each held for a few frames: the
// meshes of the same quantity and scale, their colours on one scale (the
// lowest and highest over every step).
class StepAnimation {
public:
  StepAnimation() = default;
  // Empty unless there are two or more meshes, none empty.
  explicit StepAnimation(std::vector<ResultsMesh> steps);

  bool empty() const { return m_steps.empty(); }
  int count() const { return static_cast<int>(m_steps.size()); }
  // The step shown at tick `tick` (each step held for `kHold` ticks, the
  // last one twice as long before it starts again).
  const ResultsMesh& frame(int tick) const;
  // "Simulation step animation: Bar, 4 steps": the log line the UI tests
  // read.
  QString log() const;

  static constexpr int kHold = 12;

private:
  std::vector<ResultsMesh> m_steps;
};

} // namespace mitcad::simulate
