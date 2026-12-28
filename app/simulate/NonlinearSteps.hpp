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
#include "../framework/NoteTable.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"

#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad::simulate {

// A load factor as a percentage with at most two decimals: "75 %",
// "82.5 %". Here and in the lines below a no-break space (withUnit) keeps a
// number and its unit on one line; a log line made from them goes through
// loggedText.
QString percentText(double factor);

// "Step 3: 75 %": one of the `nonlinear.steps` the results queries answer
// with. Empty for an entry without a name.
QString stepLabel(const QJsonObject& step);

// The convergence history of the results' `nonlinear` part, one line per
// load increment tried, oldest first: "0 % to 25 %: 3 iterations,
// residuals 1, 0.0123, 2.1e-05, 3.4e-11" or "75 % to 100 %: did not
// converge, residuals 1, 3.2, 41". A running solve's increments
// (`nonlinear_increments` as the `history`, mitcad#7002) also have why one
// did not converge: "...; halved: an element turned inside out", or
// "stopped" when it may be halved no more.
QStringList convergenceLines(const QJsonObject& nonlinear);

// The load–displacement curve a probe answers with (`probe.curve`), one
// line per step: "75 %: 0.112 mm", the displacement's size in `length`.
QStringList curveLines(const QJsonArray& curve, const QuantityUnit& length);

// The same curve as Load–Displacement's chart (mitcad#3354): the
// displacement's size in `length` along, the share of the load in % up,
// from the unloaded start (0, 0) through every step. Empty without steps.
NoteChart curveChart(const QJsonArray& curve, const QuantityUnit& length);

// The first picture of a nonlinear study's results with rubber
// (mitcad#6862): "contact_pressure" when its contacts were calculated, else
// "stretch". Empty for other results, which keep their own first picture.
QString firstRubberQuantity(const QJsonObject& results);

// The rubber's largest stretch in the shown step of the results' `nonlinear`
// part: "Largest stretch 1.42 in Seal (1 is the undeformed length)". Empty
// for a step without rubber.
QString stretchLine(const QJsonObject& nonlinear, const QString& step);

// The force over the movement of each support that moves its faces (the
// `nonlinear.squeeze` of the results queries, mitcad#6862), a line per step:
// "Movement (mm) | Force (N)", "Step 1: 0.125 | 0.21", each column on its
// decimal axis (mitcad#6998); the lines of several supports named with
// theirs, "Lid: Step 1". Empty without one.
NoteTable squeezeTable(const QJsonObject& nonlinear, const QuantityUnit& length, const QuantityUnit& force);

// The name of the only support in that table, for its heading; empty for none
// or several.
QString squeezeSupport(const QJsonObject& nonlinear);

// The same as a chart: the movement along, the force up, from the start (0, 0)
// through every step; several supports as named curves. Empty without one.
NoteChart squeezeChart(const QJsonObject& nonlinear, const QuantityUnit& length, const QuantityUnit& force);

// The tensile strength against a load case's largest stress (mitcad#3354;
// a case of the results queries, its stresses in MPa shown in `stress`):
// "Largest von Mises stress 264.7 MPa: 66.2 % of the tensile strength there
// (400 MPa)" and "Lowest tensile strength over the stress: 1.51", each
// when the case gives it. Empty when it gives neither (no material of its
// bodies has a tensile strength, a mode shape's relative stresses). With
// `largeDisplacements` the stress is over the section as it has become and
// the strength over the first one: over 100 % a line says so.
QStringList strengthLines(const QJsonObject& resultsCase, const QuantityUnit& stress, bool largeDisplacements);

// The status line of a running solve in its own loop (mitcad#6789), from its
// progress: a nonlinear one's "Solving Bar: step 2 of 100, 1.5% of the load,
// iteration 7 of 50", with ", halved 3 times" while its increment is smaller
// than a load step (the words of Nonlinear Settings); the contacts' "Solving
// Bar: Load case 1, step 2 of 4, iteration 7"; a thermal one's with radiation
// "Solving Bar: iteration 3 of 50". The load is never rounded to 0 or 100
// before it is there. Empty for another solve and before the loop.
QString loopSolvingText(const QString& study, const QJsonObject& progress);

// What a study that is being solved shows last in the session
// (MainWindow's m_simulationDisplays, mitcad#6969) says of its load steps:
// `step_so_far`, the last step kept (which gives way to the next) or one
// chosen before it; and that a mesh was looked at when there were steps, so
// that it stays in their place.
inline const QString kStepSoFar = QStringLiteral("step_so_far");
inline const QString kLastStep = QStringLiteral("last");
inline const QString kChosenStep = QStringLiteral("chosen");
inline const QString kMeshOverSteps = QStringLiteral("over_steps");

// "Simulation increment 3 of Bar: 0.5 % to 0.75 %: converged in 7 iteration(s)"
// or "...: not converged after 50 iteration(s) (<why>), halved" ("stopped" when
// it may be halved no more): the session log's line of an ended increment,
// the `number`th (mitcad#6789).
QString incrementLog(const QString& study, qsizetype number, const QJsonObject& increment);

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
