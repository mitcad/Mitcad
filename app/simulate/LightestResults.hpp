// SPDX-License-Identifier: MIT
// The target Lightest in words (mitcad#6645,
// app/command-notes/simulate-lightest.md): what the search for the lightest shape
// (`simulation_results`' `topology.lightest`) or the lightest print
// (`printed.optimised.lightest`) found, the same for both, and where a
// running one is, for the Results panel, Optimization History, the status
// line, the message band and the log lines the UI tests read. What the model
// says itself (`messages`) is translated by the caller's `Say`. What a person
// reads keeps a number and its unit together with a no-break space
// (withUnit); a log line has ordinary spaces. Plain Qt; read by the unit test
// lightest_results.
#pragma once

#include <functional>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// A message of the model as the user reads it (modelMessage).
using Say = std::function<QString(const QString&)>;

// The numbers beside what is wanted, one per line: the mass with `share` (0
// to 1) of the design space or, for a print, of the infill; the lowest safety
// factor (a print's two); the kept regions' beside it; the loaded faces'
// displacement and its limit; each load case's buckling multiplier.
QStringList lightestLines(const QJsonObject& lightest, double share, const Units& units);

// The search's rounds, one per line: "Round 2 (chosen): 0.123 kg, lowest
// safety factor 2.03, holds", each one whole text of the catalogs
// (mitcad#7225).
QStringList lightestRoundLines(const QJsonObject& lightest, const Units& units);
// One of them, `round` of the `rounds` array.
QString lightestRoundLine(const QJsonObject& lightest, const QJsonObject& round, const Units& units);

// What the model says of the result, as sentences: how the search ended
// first; the thin members that can buckle only with `buckling`.
QStringList lightestSentences(const QJsonObject& lightest, bool buckling, const Say& say);
// What is said of the thin members that can buckle, and their places in the
// view (a notice's places, the mode's largest movement), painted while the
// pointer is over it.
QStringList bucklingSentences(const QJsonObject& lightest, const Say& say);
QJsonArray bucklingPlaces(const QJsonObject& lightest);
// Whether one of its messages is a warning: it does not hold, or a thin
// member can buckle.
bool lightestWarns(const QJsonObject& lightest);
// Whether it holds what is wanted and was looked for to the end.
bool lightestSucceeded(const QJsonObject& lightest);

// The message band's text after a solve: the study, how the search ended and
// the numbers in short.
QString lightestSummary(const QString& study, const QJsonObject& lightest, double share, const Units& units,
                        const Say& say);

// How much less plastic the lightest print takes than the study's own print
// settings and than the lightest uniform infill that holds.
QStringList lessPlasticLines(const QJsonObject& optimised);

// The status line of a running search for the lightest shape
// (app/command-notes/solve-status-line.md), of its progress'
// `topology.lightest`: "Solving Topology1: round 2 of 5, iteration 45, 0.123
// kg so far, safety factor 1.90"; the mass and the factor are left out while
// they are not known. A print's is infillSolvingText (InfillResults.hpp).
QString lightestSolvingText(const QString& study, const QJsonObject& progress, int iteration, const Units& units);

// "Simulation lightest of Topology1: holds yes, end found, mass 0.1234, safety
// 2.031 of 2, displacement 0.123 of none, buckling 3.21, rounds 2": the log
// line the UI tests read.
QString lightestLog(const QString& study, const QJsonObject& lightest);

} // namespace mitcad::simulate
