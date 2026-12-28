// SPDX-License-Identifier: MIT
// An optimized infill in words (mitcad#6068, app/COMMANDS.md "The Simulate
// workspace: Optimize Infill"): what a print strength study's results
// (`simulation_results`' `printed.optimised`) and a running solve's progress
// (`infill`) say, for the Results panel, the legend, the status line and the
// log lines the UI tests read. Densities are in percent, as the model gives
// them. What a person reads keeps a number and its unit together with a
// no-break space (withUnit); a log line has ordinary spaces. Plain Qt; read
// by the unit test infill_results.
#pragma once

#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad::simulate {

// A zone: its infill density in percent and its share (0 to 1) of the
// infill's volume.
struct InfillZone {
  double density = 0.0;
  double share = 0.0;
};

// The zones of a `zones` array; one without both numbers is left out.
std::vector<InfillZone> infillZones(const QJsonArray& zones);

// "15 %: 52 % of the infill", one per zone from the lightest.
QStringList infillZoneLines(const std::vector<InfillZone>& zones);

// The wall loop counts tried, one per line: "3 wall loops (chosen): infill
// 21.4 %, stiffness 1.18, safety 2.1 material, 1.6 layers", "5 wall loops:
// heavier than the budget", "6 wall loops: no interior left"; of the
// lightest print (mitcad#6645) each count's mass and whether it holds. A
// factor the results do not have is a dash, here as in the comparison:
// "stiffness –".
QStringList infillTriedLines(const QJsonObject& optimised);

// What the zones are better or worse in than the uniform infill of the same
// mass: the stiffness gained, both safety factors beside the uniform
// infill's, a lower one said in words, and the estimated mass and filament.
// The lightest print's: how much less plastic it takes, and the estimate.
QStringList infillComparisonLines(const QJsonObject& optimised);

// The Results panel's whole note: the wall loops chosen, the zones, the
// comparison and the counts tried. Empty without an optimized infill.
QString infillNote(const QJsonObject& optimised);

// The status line of a running solve, of its progress' `infill`: "Solving
// PrintStrength1: infill with 3 wall loops (2 of 3), iteration 12"; of the
// lightest print also its round, the mass so far and the safety factor.
QString infillSolvingText(const QString& study, const QJsonObject& infill);

// "Simulation infill of PrintStrength1: 3 wall loops, zones 15 38 70 %,
// stiffness gain 0.18, tried 2 3 4, lower safety none": the log line the UI
// tests read; empty without an optimized infill.
QString infillLog(const QString& study, const QJsonObject& optimised);

} // namespace mitcad::simulate
