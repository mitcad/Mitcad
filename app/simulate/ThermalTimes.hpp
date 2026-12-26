// SPDX-License-Identifier: MIT
// Thermal studies over time in the Simulate workspace (mitcad#6152,
// app/COMMANDS.md "The Simulate workspace: thermal studies over time"): the
// unit a study's times are shown in (the model keeps seconds), a
// condition's table of time and factor as a panel's text, from a CSV file
// and as an on and an off time, the results' lines, the probes' curves as a
// chart and a table, a solve's log line, and which time each picture of the
// animation shows. Plain Qt Core, so that a unit test reads it; the window
// asks the model and draws (MainWindowSimulateTransient.cpp).
#pragma once

#include "../framework/NoteChart.hpp"
#include "../framework/NoteTable.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"

#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad::simulate {

// The Results panel's quantity of simulation_field that says when each
// place first has a temperature.
inline const QString kTimeToReach = QStringLiteral("time_to_reach");

// The unit of a time by its name ("s", "min", "h"); seconds for another.
QuantityUnit timeUnit(const QString& name);
// The unit a time of this many seconds, and every time up to it, is shown
// in: seconds below 2 min, minutes below 2 h, hours from there, as the
// model's report writes them.
QuantityUnit timeUnitFor(double seconds);
// A number of a time as a field keeps it: "12.5", "0.75".
QString timeNumber(double seconds, const QuantityUnit& unit);
// "12.5 min", with a no-break space (withUnit), here and in the lines and
// the table below; a log line made from them goes through loggedText.
QString timeText(double seconds, const QuantityUnit& unit);

// A condition's rows of time (s) and factor (the model's `time_table`), or
// why the text or the file does not give them, for the user.
struct TimeTable {
  QJsonArray rows;
  QString problem;
};
// "0 1; 10 1; 10 0": a time in `unit` and a factor in each pair.
TimeTable timeTableOf(const QString& text, const QuantityUnit& unit);
QString timeTableText(const QJsonArray& rows, const QuantityUnit& unit);
// A CSV file's first two columns, the time in `unit` and the factor:
// separated by commas, semicolons or tabs (with a semicolon or a tab a
// comma may be the decimal sign); a first line that is not two numbers is
// its heading, empty lines are passed over.
TimeTable timeTableOfCsv(const QString& csv, const QuantityUnit& unit);
// Why the file of this name was not imported, for the user: the table's
// `problem` and what the file needs, its times in `unit`.
QString timesNotImported(const QString& file, const QString& problem, const QuantityUnit& unit);

// A condition on from one time to another (none: to the end), off before
// and after.
struct TimeSwitch {
  double on = 0.0;
  std::optional<double> off;
};
QJsonArray switchRows(const TimeSwitch& times);
// The on and off times of rows that switchRows could have made; none for
// any other table.
std::optional<TimeSwitch> switchOf(const QJsonArray& rows);

// The last time solved of the results' `thermal.over_time`; 0 without one.
double lastTime(const QJsonObject& overTime);
// The Results panel's lines: the highest and the lowest temperature of the
// whole time with when they are, how many steps were solved and are kept,
// and how far a cancelled solve came.
QStringList overTimeLines(const QJsonObject& overTime, const QuantityUnit& temperature);
// "Simulation over time of Cooling: 142 steps, 72 times kept to 3600 of
// 3600 s, completed": the log line the UI tests read.
QString overTimeLog(const QString& study, const QJsonObject& overTime);

// The probes' temperatures over time: a curve for each of the first `most`
// probes that lie in the bodies, and a line of the table for each kept time
// with a column for every probe ("–" outside the bodies). Empty without
// probes.
NoteChart probeCurves(const QJsonObject& overTime, const QuantityUnit& temperature, int most);
NoteTable probeTable(const QJsonObject& overTime, const QuantityUnit& temperature);

// The mesh's values, probes and iso-surfaces from seconds into `unit`
// (Time to reach a temperature).
void showTimesIn(ResultsMesh& mesh, const QuantityUnit& unit);

// The animation over time: pictures at even times from the start to the
// last time solved, over and over, the last one held.
constexpr int kTimePictures = 40;
constexpr int kLastPictureHeld = 12;
// The picture at a tick of the timer, 0 to kTimePictures - 1.
int timePictureAt(int tick);
// Its time (s) when the last one is `last`.
double timeOfPicture(int picture, double last);

} // namespace mitcad::simulate
