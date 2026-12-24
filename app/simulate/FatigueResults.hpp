// SPDX-License-Identifier: MIT
// A fatigue study's answers in words, tables and a chart (mitcad#6150,
// app/COMMANDS.md "The Simulate workspace: Fatigue"): what the
// simulation_fatigue_curve and simulation_results queries say of a body's S-N
// curve, of the part's factors and of its life, for the Fatigue tab's
// panels. Stresses in the design's unit. Plain Qt Core; read by the unit
// test fatigue_results.
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include "../framework/NoteChart.hpp"
#include "../framework/NoteTable.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// A life in words: "84 100 cycles", "under one cycle", "over
// 1 000 000 000 cycles", and "without end" for null (under the endurance
// limit).
QString lifeText(const QJsonValue& life);

// A stress in the design's unit with its name ("121 MPa"); none: a dash.
QString stressText(const QJsonValue& stress, const Units& units);

// What each of the part's factors does to the curve and the endurance limit
// before and after them, from a `curve` of either query.
NoteTable factorTable(const QJsonObject& curve, const Units& units);

// A body's numbers where it cracks first, from a row of the results'
// `bodies`.
NoteTable fatigueNumbers(const QJsonObject& body, const Units& units);

// The load cycles there: the times each is asked for, its stress, the life
// under it alone and the damage it does.
NoteTable eventTable(const QJsonObject& body, const Units& units);

// The S-N curve, both axes in powers of ten: the smooth specimen's dashed,
// the part's solid, each level at its endurance limit, and a ring at each of
// `events` (its life and its equivalent alternating stress; one that never
// cracks it at the chart's right side). Empty without points.
NoteChart snChart(const QJsonObject& curve, const QJsonArray& events, const Units& units);

} // namespace mitcad::simulate
