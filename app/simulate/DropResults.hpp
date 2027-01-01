// SPDX-License-Identifier: MIT
// A drop study in words, tables and charts (mitcad#7011,
// app/command-notes/drop.md): the speed of an impact, how long a solve takes
// and how far it is, and what the simulation_results query's `drop` says of
// the impact, for the Drop Test tab's panels, the player under the view and the
// status line. Values come in the model's units (mm, MPa, N, kg, J, s, g) and
// are shown in the design's; times in ms. Plain Qt Core; read by the unit
// test drop_results.
#pragma once

#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "../framework/NoteChart.hpp"
#include "../framework/NoteTable.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// The unit of an energy: J, or ft·lbf in an inch design.
QuantityUnit dropEnergyUnit(const Units& units);
// The unit of a speed: m/s or ft/s.
QuantityUnit dropSpeedUnit(const Units& units);

// The speed, in m/s, of what has fallen `height` mm.
double impactSpeed(double height);
// The diameter, in mm, of a steel ball of `mass` kg: the ball the model takes
// when no diameter is given.
double steelBallDiameter(double mass);

// Three digits, a number of four or more in full: "0.42", "52.3", "2340".
QString dropNumber(double value);
// "0.42 ms" of a time in seconds.
QString dropTimeText(double seconds);
// "0.42 of 1.3 ms": a moment and the end of the time solved.
QString dropMomentText(double seconds, double end);

// A solve's time before it starts, from the `solve` of the
// simulation_mesh_estimate query: "Solving takes about 12 min: 1.3 ms of the
// impact in 30000 steps." With `automatic` "Solving takes up to about 12 min,
// less when the impact is over sooner: …". Empty without one.
QString dropEstimateText(const QJsonObject& solve);
// The status line of a running solve: "Solving DropTest1: 45%, about 3 min left".
// `elapsed` is how long it has been solving (s), `estimate` how long it was to
// take (s, 0: not known); the time left is of what it has taken so far once
// that tells anything. `automatic`: the solve may end before its planned time,
// so it is "up to about 3 min left".
QString dropSolvingText(const QString& study, double fraction, double elapsed, double estimate, bool automatic);

// Whether a body yields, passes its tensile strength or breaks.
bool dropDamages(const QJsonObject& drop);
// What happened, in a sentence or two: "The highest stress is 52.3 MPa in
// Body1, after 0.42 ms. Body1 has yielded by 0.3 ms."
QString dropVerdict(const QJsonObject& drop, const Units& units);

// The largest force on the floor, on the ball and of the displacement, each
// with its moment.
NoteTable dropNumbers(const QJsonObject& drop, const Units& units);
// The bodies side by side, a column each: their stress and its moment, their
// strengths, when they have yielded, what is left of it, and their
// deceleration.
NoteTable dropBodies(const QJsonObject& drop, const Units& units);
// The mass that mass scaling added; empty for none.
QString dropAddedMass(const QJsonObject& drop, const Units& units);

// The forces and the bodies' decelerations over the time, a ring at each
// curve's largest value.
NoteChart dropForceChart(const QJsonObject& drop, const Units& units);
NoteChart dropDecelerationChart(const QJsonObject& drop);

// The solve's own check: where the energy is at the end, over the time, and
// how much was missing at most.
NoteTable dropEnergies(const QJsonObject& drop, const Units& units);
NoteChart dropEnergyChart(const QJsonObject& drop, const Units& units);
QString dropEnergySummary(const QJsonObject& drop);

// The moments kept (s), in order.
std::vector<double> dropTimes(const QJsonObject& drop);
// The one nearest to `time`; 0 without any.
int nearestDropTime(const std::vector<double>& times, double time);

} // namespace mitcad::simulate
