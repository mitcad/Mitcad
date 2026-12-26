// SPDX-License-Identifier: MIT
// Thermal studies over time in the Simulate workspace (mitcad#6152,
// simulate/ThermalTimes.hpp): the times' units, a condition's table as the
// panel's text, from a CSV file and as an on and an off time, the results'
// lines and log line, the probes' curves and table, the values of Time to
// reach a temperature and the animation's times.
#include "UnitTests.hpp"
#include "simulate/ThermalTimes.hpp"

#include <cmath>
#include <cstdio>
#include <optional>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "thermal_times.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::simulate;

double cell(const QJsonArray& rows, int row, int column) { return rows.at(row).toArray().at(column).toDouble(-1.0); }

QJsonObject probe(const QString& name, const QJsonValue& temperatures) {
  return {{QStringLiteral("name"), name}, {QStringLiteral("temperatures"), temperatures}};
}

// A body warmed to 60 °C in ten minutes and let cool until 30 min.
QJsonObject cooling() {
  return {{QStringLiteral("end"), 1800.0},
          {QStringLiteral("completed"), true},
          {QStringLiteral("steps"), 142},
          {QStringLiteral("times"), QJsonArray{0.0, 600.0, 1800.0}},
          {QStringLiteral("highest"), QJsonObject{{QStringLiteral("value"), 60.0}, {QStringLiteral("time"), 600.0}}},
          {QStringLiteral("lowest"), QJsonObject{{QStringLiteral("value"), 20.0}, {QStringLiteral("time"), 0.0}}},
          {QStringLiteral("probes"), QJsonArray{probe(QStringLiteral("P1"), QJsonArray{20.0, 60.0, 25.5}),
                                                probe(QStringLiteral("Outside"), QJsonValue()),
                                                probe(QStringLiteral("P2"), QJsonArray{20.0, 58.0, 25.0})}}};
}

void units() {
  CHECK(timeUnitFor(119.0).name == QStringLiteral("s"));
  CHECK(timeUnitFor(120.0).name == QStringLiteral("min"));
  CHECK(timeUnitFor(7199.0).name == QStringLiteral("min"));
  CHECK(timeUnitFor(7200.0).name == QStringLiteral("h"));
  CHECK(timeUnit(QStringLiteral("h")).size == 3600.0);
  CHECK(timeUnit(QStringLiteral("days")).name == QStringLiteral("s"));
  // A time and its unit stay on one line (mitcad#6612).
  CHECK(timeText(750.0, timeUnit(QStringLiteral("min"))) == QStringLiteral("12.5\u00a0min"));
  CHECK(timeText(0.0, timeUnit(QStringLiteral("h"))) == QStringLiteral("0\u00a0h"));
  // No exponent for a long one.
  CHECK(timeText(123456.0 * 3600.0, timeUnit(QStringLiteral("h"))) == QStringLiteral("123456\u00a0h"));
  CHECK(timeNumber(45.0, timeUnit(QStringLiteral("min"))) == QStringLiteral("0.75"));
}

void tables() {
  const QuantityUnit minutes = timeUnit(QStringLiteral("min"));
  const TimeTable typed = timeTableOf(QStringLiteral(" 0 1; 10, 1 ;10 0.5; "), minutes);
  CHECK(typed.problem.isEmpty());
  CHECK(typed.rows.size() == 3);
  CHECK(cell(typed.rows, 1, 0) == 600.0 && cell(typed.rows, 1, 1) == 1.0);
  CHECK(cell(typed.rows, 2, 0) == 600.0 && cell(typed.rows, 2, 1) == 0.5);
  CHECK(timeTableText(typed.rows, minutes) == QStringLiteral("0 1; 10 1; 10 0.5"));
  for (const char* wrong : {"", " ; ", "0", "0 1 2", "0 one", "0 nan"}) {
    const TimeTable refused = timeTableOf(QString::fromLatin1(wrong), minutes);
    CHECK(refused.rows.isEmpty() && !refused.problem.isEmpty());
  }

  // A heading, both line ends, an empty line.
  const TimeTable read =
      timeTableOfCsv(QStringLiteral("Time (min),Factor\r\n0,1\r\n\r\n2.5,0.5\n10,0\n"), minutes);
  CHECK(read.problem.isEmpty());
  CHECK(read.rows.size() == 3);
  CHECK(cell(read.rows, 1, 0) == 150.0 && cell(read.rows, 1, 1) == 0.5);
  // Decimal commas between semicolons, quotes, a byte order mark, a third
  // column passed over.
  const TimeTable european =
      timeTableOfCsv(QChar(0xFEFF) + QStringLiteral("\"0\";\"0,5\";a\n1,5;1;b\n"), minutes);
  CHECK(european.rows.size() == 2);
  CHECK(cell(european.rows, 0, 1) == 0.5 && cell(european.rows, 1, 0) == 90.0);
  CHECK(timeTableOfCsv(QStringLiteral("0\t1\n5\t0\n"), minutes).rows.size() == 2);
  // The line that is wrong is named as an editor counts it.
  const TimeTable broken = timeTableOfCsv(QStringLiteral("t,f\n0,1\n\nfive,1\n"), minutes);
  CHECK(broken.rows.isEmpty());
  CHECK(broken.problem == QStringLiteral("Line 4 of the file is not a time and a factor."));
  CHECK(timeTableOfCsv(QStringLiteral("t,f\n"), minutes).problem ==
        QStringLiteral("The file has no lines with a time and a factor."));
  // The whole message of a file that is no table (mitcad#6591): what was not
  // done, why, and what the file needs. A % in the file's name stays.
  const TimeTable prose =
      timeTableOfCsv(QStringLiteral("Heater on at noon\nOff after ten minutes\n"), minutes);
  CHECK(prose.rows.isEmpty());
  CHECK(timesNotImported(QStringLiteral("notes.csv"), prose.problem, minutes) ==
        QStringLiteral("Could not import notes.csv. Line 2 of the file is not a time and a factor. "
                       "The file needs a column of times (min) and one of factors."));
  CHECK(timesNotImported(QStringLiteral("50%2.csv"), timeTableOfCsv(QString(), minutes).problem,
                         timeUnit(QStringLiteral("h"))) ==
        QStringLiteral("Could not import 50%2.csv. The file has no lines with a time and a factor. "
                       "The file needs a column of times (h) and one of factors."));
}

void switches() {
  const QJsonArray both = switchRows({60.0, 600.0});
  CHECK(both.size() == 5);
  CHECK(cell(both, 1, 0) == 60.0 && cell(both, 1, 1) == 0.0);
  CHECK(cell(both, 2, 0) == 60.0 && cell(both, 2, 1) == 1.0);
  CHECK(cell(both, 4, 0) == 600.0 && cell(both, 4, 1) == 0.0);
  std::optional<TimeSwitch> read = switchOf(both);
  CHECK(read && read->on == 60.0 && read->off == 600.0);
  read = switchOf(switchRows({0.0, 600.0}));
  CHECK(read && read->on == 0.0 && read->off == 600.0);
  read = switchOf(switchRows({60.0, std::nullopt}));
  CHECK(read && read->on == 60.0 && !read->off);
  // On all the time: one row.
  CHECK(switchRows({0.0, std::nullopt}).size() == 1);
  // A ramp, a half power and a table that goes on again are tables.
  CHECK(!switchOf(QJsonArray{QJsonArray{0.0, 0.0}, QJsonArray{60.0, 1.0}}));
  CHECK(!switchOf(QJsonArray{QJsonArray{0.0, 0.5}, QJsonArray{60.0, 0.0}}));
  CHECK(!switchOf(QJsonArray{QJsonArray{0.0, 1.0}, QJsonArray{60.0, 1.0}, QJsonArray{60.0, 0.0},
                             QJsonArray{90.0, 0.0}, QJsonArray{90.0, 1.0}}));
  CHECK(!switchOf(QJsonArray()));
}

void results() {
  const QuantityUnit celsius{QStringLiteral("°C"), 1.0, 0.0};
  const QuantityUnit fahrenheit{QStringLiteral("°F"), 5.0 / 9.0, 32.0};
  QStringList lines = overTimeLines(cooling(), celsius);
  CHECK(lines.size() == 3);
  // A temperature and its unit stay on one line (mitcad#6603), a time and its
  // unit too (mitcad#6612).
  CHECK(lines.value(0) == QStringLiteral("Highest of the whole time: 60\u00a0°C at 10\u00a0min"));
  CHECK(lines.value(1) == QStringLiteral("Lowest of the whole time: 20\u00a0°C at 0\u00a0min"));
  CHECK(lines.value(2).contains(QStringLiteral("142")) && lines.value(2).contains(QStringLiteral("3 times kept")));
  CHECK(overTimeLines(cooling(), fahrenheit).value(0).contains(QStringLiteral("140\u00a0°F")));
  CHECK(overTimeLog(QStringLiteral("Cooling"), cooling()) ==
        QStringLiteral("Simulation over time of Cooling: 142 steps, 3 times kept to 1800 of 1800 s, completed"));
  CHECK(lastTime(cooling()) == 1800.0 && lastTime(QJsonObject()) == 0.0);
  CHECK(overTimeLines(QJsonObject(), celsius).isEmpty());

  // Cancelled on the way.
  QJsonObject stopped = cooling();
  stopped.insert(QStringLiteral("completed"), false);
  stopped.insert(QStringLiteral("times"), QJsonArray{0.0, 600.0});
  lines = overTimeLines(stopped, celsius);
  CHECK(lines.size() == 4);
  CHECK(lines.value(3).startsWith(QStringLiteral("Canceled at 10\u00a0min of 30\u00a0min.")));
  CHECK(overTimeLog(QStringLiteral("Cooling"), stopped).endsWith(QStringLiteral("to 600 of 1800 s, canceled")));

  // A curve for each probe inside the bodies, a column for every one.
  const mitcad::NoteChart chart = probeCurves(cooling(), celsius, 6);
  CHECK(chart.series.size() == 2);
  CHECK(chart.xTitle == QStringLiteral("Time (min)") && chart.yTitle == QStringLiteral("Temperature (°C)"));
  if (chart.series.size() == 2) {
    CHECK(chart.series[1].name == QStringLiteral("P2"));
    CHECK(chart.series[0].points.size() == 3);
    CHECK(chart.series[0].points[1] == QPointF(10.0, 60.0));
  }
  CHECK(probeCurves(cooling(), celsius, 1).series.size() == 1);
  CHECK(probeCurves(QJsonObject(), celsius, 6).isEmpty());
  const mitcad::NoteTable table = probeTable(cooling(), celsius);
  CHECK(table.columns == QStringList({QStringLiteral("P1"), QStringLiteral("Outside"), QStringLiteral("P2")}));
  CHECK(table.lines.size() == 3);
  if (table.lines.size() == 3) {
    CHECK(table.lines[1].name == QStringLiteral("10\u00a0min"));
    CHECK(table.lines[1].cells ==
          QStringList({QStringLiteral("60\u00a0°C"), QStringLiteral("–"), QStringLiteral("58\u00a0°C")}));
  }
}

void pictures() {
  ResultsMesh mesh;
  mesh.points = {0.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f};
  mesh.values = {60.0f, 90.0f, 120.0f};
  mesh.triangles = {0, 1, 2};
  mesh.min = 60.0;
  mesh.max = 120.0;
  mesh.unit = QStringLiteral("s");
  mesh.title = QStringLiteral("Time to reach 60 °C");
  mesh.note = QStringLiteral("the highest color: not reached");
  ResultsProbe never;
  never.name = QStringLiteral("P1");
  never.notReached = true;
  mesh.probes.push_back(never);
  showTimesIn(mesh, timeUnit(QStringLiteral("min")));
  CHECK(mesh.min == 1.0 && mesh.max == 2.0 && mesh.unit == QStringLiteral("min"));
  CHECK(std::abs(mesh.values[1] - 1.5f) < 1e-6f);
  CHECK(mesh.probeLabel(mesh.probes.front()) == QStringLiteral("P1 not reached"));
  CHECK(legendText(mesh).footer.endsWith(QStringLiteral("; the highest color: not reached")));

  CHECK(timePictureAt(0) == 0);
  CHECK(timePictureAt(kTimePictures - 1) == kTimePictures - 1);
  CHECK(timePictureAt(kTimePictures + kLastPictureHeld - 1) == kTimePictures - 1);
  CHECK(timePictureAt(kTimePictures + kLastPictureHeld) == 0);
  CHECK(timeOfPicture(0, 1800.1) == 0.0);
  CHECK(timeOfPicture(kTimePictures - 1, 1800.1) == 1800.1);
  CHECK(std::abs(timeOfPicture(1, 3900.0) - 100.0) < 1e-9);
}

} // namespace

int thermalTimesTests() {
  failures = 0;
  units();
  tables();
  switches();
  results();
  pictures();
  return failures;
}

MITCAD_UNIT_TEST(thermalTimesTests);
