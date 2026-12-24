// SPDX-License-Identifier: MIT
// A strength study's load cases and a case's reactions beside its loads
// (mitcad#6149; app/COMMANDS.md "The Simulate workspace: load cases, forces
// by geometry, reactions and the mesh before the solve"): the cases of the
// model's JSON ("loads": [["Push", 1.5], ...]) as the panels and the Browser
// show them, and the Results panel's table. Plain Qt Core, read by the unit
// test load_cases.
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include "../framework/NoteTable.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// What the Load Case choice of a new load's panel keeps: every case, or one
// by its name.
QString everyLoadCase();
QString oneLoadCase(const QString& name);

// Whether a load of the study is listed in its load cases: a point mass is
// in every case without being listed, and the model refuses one that is
// (mitcad#6151).
bool inLoadCases(const QJsonObject& load);

// `cases` with a load just added in those `chosen`, with the factor 1.
QJsonArray casesWithLoad(const QJsonArray& cases, const QString& load, const QString& chosen);

// A case's loads with their factors in one line: "Push × 1.5, Spin", a
// factor of 1 left out; "no loads" without any.
QString loadCaseLoads(const QJsonObject& loadCase);

// A factor as it is typed: the shortest text that reads as it.
QString factorText(double factor);

// A solved case's supports (an entry of simulation_results' `cases`): a line
// each with its force and its moment about the design's origin in the
// units, in `reactions`' order, then the reactions' sum and the loads' sum;
// empty for results without them (a mode's shape, a thermal study).
NoteTable reactionsTable(const QJsonObject& solvedCase, const Units& units);

} // namespace mitcad::simulate
