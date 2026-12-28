// SPDX-License-Identifier: MIT
// An airflow study without a window (mitcad#6076, simulate/AirflowResults.hpp),
// from answers as the model gives them.
#include "AskedTexts.hpp"
#include "UnitTests.hpp"
#include "simulate/AirflowResults.hpp"
#include "simulate/SimulationUnits.hpp"

#include <cmath>
#include <cstdio>
#include <optional>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QLocale>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "airflow_results.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::simulate;

bool isNear(double a, double b, double by = 1e-6) { return std::abs(a - b) <= by; }

// Two lines along X: one of 10 mm in 1 s and one of 20 mm in 4 s, slower in
// its second half; a third whose arrays do not agree.
QJsonObject flowLines() {
  return {{QStringLiteral("lines"),
           QJsonArray{QJsonObject{{QStringLiteral("points"), QJsonArray{0, 0, 0, 10, 0, 0}},
                                  {QStringLiteral("speeds"), QJsonArray{2.0, 4.0}},
                                  {QStringLiteral("times"), QJsonArray{0.0, 1.0}}},
                      QJsonObject{{QStringLiteral("points"), QJsonArray{0, 5, 0, 10, 5, 0, 20, 5, 0}},
                                  {QStringLiteral("speeds"), QJsonArray{3.0, 1.0, 0.5}},
                                  {QStringLiteral("times"), QJsonArray{0.0, 1.0, 4.0}}},
                      QJsonObject{{QStringLiteral("points"), QJsonArray{0, 0, 0}},
                                  {QStringLiteral("speeds"), QJsonArray{1.0, 1.0}},
                                  {QStringLiteral("times"), QJsonArray{0.0, 1.0}}}}}};
}

void lineTests() {
  const std::vector<AirflowLine> lines = airflowLines(flowLines());
  CHECK(lines.size() == 2);
  CHECK(lines.size() == 2 && lines[1].size() == 3);
  // Plain for the pressure, by the air's speed in the shown unit otherwise.
  const std::vector<FlowLine> plain = airflowSceneLines(lines, nullptr);
  CHECK(plain.size() == 2 && plain[0].values.empty() && plain[1].points.size() == 3);
  const QuantityUnit feet{QStringLiteral("ft/s"), 0.3048};
  const std::vector<FlowLine> colored = airflowSceneLines(lines, &feet);
  CHECK(colored.size() == 2 && colored[0].values.size() == 2 && isNear(colored[0].values[0], 2.0 / 0.3048));
  const std::optional<AirflowRange> range = airflowSpeeds(lines, {7.0f});
  CHECK(range && isNear(range->low, 0.5) && isNear(range->high, 7.0));
  CHECK(!airflowSpeeds({}, {}));
}

void dotTests() {
  const std::vector<AirflowLine> lines = airflowLines(flowLines());
  // A twelfth of the longer one's 4 s.
  CHECK(isNear(airflowDotStep(lines), 4.0 / 12.0));
  CHECK(airflowDotStep({}) == 0.0);
  // Half a second apart: 0, 0.5 and 1 s on the first line, 0 to 4 s on the
  // second, where a dot is 1.67 mm further each time after the first second.
  const std::vector<float> dots = airflowDots(lines, 0.5, 0.0);
  CHECK(dots.size() == 3 * (3 + 9));
  CHECK(dots.size() > 5 && isNear(static_cast<double>(dots[3]), 5.0, 1e-4));
  // A whole step on looks the same; half a step on lies between.
  CHECK(airflowDots(lines, 0.5, 1.0) == dots);
  const std::vector<float> between = airflowDots(lines, 0.5, 0.5);
  CHECK(!between.empty() && isNear(static_cast<double>(between[0]), 2.5, 1e-4));
  CHECK(airflowDots(lines, 0.0, 0.0).empty());
  // 25 pictures a second where drawing is quick; where one takes a second,
  // two thirds of the time are the user's (mitcad#6867).
  CHECK(airflowDotPause(0) == 40 && airflowDotPause(5) == 40);
  CHECK(airflowDotPause(1000) == 3000);
  // As fast at any rate of pictures, but never so far that the dots seem to
  // stand or to move back.
  CHECK(isNear(airflowDotAdvance(40), 0.08) && isNear(airflowDotAdvance(80), 0.16));
  CHECK(isNear(airflowDotAdvance(3000), 0.25) && airflowDotAdvance(-1) == 0.0);
}

void vortexTests() {
  QJsonObject answer{{QStringLiteral("points"), QJsonArray{0, 0, 0, 1, 0, 0, 0, 1, 0}},
                     {QStringLiteral("values"), QJsonArray{1.0, 2.0, 3.0}},
                     {QStringLiteral("triangles"), QJsonArray{0, 1, 2}}};
  CHECK(airflowVortices(answer).count() == 1);
  AirflowPicture picture;
  picture.lines = airflowLines(flowLines());
  picture.vortices = airflowVortices(answer);
  picture.animate = true;
  CHECK(picture.log(QStringLiteral("Airflow1")) ==
        QStringLiteral("Simulation airflow picture: Airflow1 2 lines, 1 vortex triangles, moving"));
  // A corner that is no point: nothing is drawn.
  answer.insert(QStringLiteral("triangles"), QJsonArray{0, 1, 3});
  CHECK(airflowVortices(answer).empty());
  CHECK(airflowVortices({}).empty());
}

void windTests() {
  for (const char* axis : {"x", "-x", "y", "-y", "z", "-z"}) {
    CHECK(windAxis(windVector(QString::fromLatin1(axis))) == QString::fromLatin1(axis));
  }
  CHECK(windAxis(QJsonArray{0, 0, -7.5}) == QStringLiteral("-z"));
  CHECK(windAxis(QJsonArray{1, 1, 0}).isEmpty());
  CHECK(!windUnit(QJsonArray{0, 0, 0}));
  CHECK(!windUnit(QJsonArray{1, 0}));
  // A 30 x 40 x 0 box: the arrow a third of its 50 mm diagonal, its tip half
  // an arrow ahead of the side the wind meets.
  const std::optional<WindArrow> arrow = windArrow(QJsonArray{2, 0, 0}, {0, 0, 0}, {30, 40, 0});
  CHECK(arrow && isNear(arrow->length, 50.0 / 3.0));
  CHECK(arrow && isNear(arrow->tip[0], -25.0 / 3.0) && isNear(arrow->tip[1], 20.0) && isNear(arrow->direction[0], 1.0));
  CHECK(!windArrow(QJsonArray{0, 0, 0}, {0, 0, 0}, {30, 40, 0}));
}

// The arrow's caption: the fluid and its speed (mitcad#7164).
void captionTests() {
  const Units metric = unitsFor(QStringLiteral("mm"));
  const QJsonObject custom{{QStringLiteral("density"), 900.0}, {QStringLiteral("viscosity"), 0.1}};
  const auto caption = [](const QJsonValue& fluid, double speed, const Units& units) {
    return flowCaption({{QStringLiteral("fluid"), fluid}, {QStringLiteral("speed"), speed}}, units);
  };
  CHECK(caption(QStringLiteral("air"), 10.0, metric) == QStringLiteral("Air 10\u00a0m/s"));
  CHECK(caption(QStringLiteral("water"), 2.0, metric) == QStringLiteral("Water 2\u00a0m/s"));
  CHECK(caption(custom, 2.0, metric) == QStringLiteral("Flow 2\u00a0m/s"));
  // Every digit before the decimal point, and an inch design's unit.
  CHECK(caption(QStringLiteral("water"), 0.25, metric) == QStringLiteral("Water 0.25\u00a0m/s"));
  CHECK(caption(QStringLiteral("water"), 1234.0, metric) == QStringLiteral("Water 1234\u00a0m/s"));
  CHECK(caption(QStringLiteral("air"), 3.048, unitsFor(QStringLiteral("in"))) == QStringLiteral("Air 10\u00a0ft/s"));
  // A study that says neither blows air at 10 m/s, as the model has it.
  CHECK(flowCaption({}, metric) == QStringLiteral("Air 10\u00a0m/s"));
}

void probeTests() {
  // A square in the XY plane seen from above, and one under it seen from
  // below: a probe goes to its own side.
  const std::vector<float> points = {0, 0, 0, 10, 0, 0, 0, 10, 0, 0, 0, -5, 10, 0, -5, 0, 10, -5};
  const std::vector<int> triangles = {0, 1, 2, 3, 5, 4};
  const AirPoint above = probeOffSurface({2, 2, 0}, 3.0, points, triangles, 2);
  CHECK(isNear(above[0], 2.0) && isNear(above[2], 3.0));
  const AirPoint below = probeOffSurface({2, 2, -5}, 3.0, points, triangles, 2);
  CHECK(isNear(below[2], -8.0));
  // The second one left out (a section's): the first is the nearest.
  CHECK(isNear(probeOffSurface({2, 2, -5}, 3.0, points, triangles, 1)[2], -2.0));
  CHECK(isNear(probeOffSurface({2, 2, 0}, 3.0, {}, {}, 0)[2], 0.0));
}

void wordTests() {
  const Units metric = unitsFor(QStringLiteral("mm"));
  CHECK(memoryText(2.72e9) == QStringLiteral("2.7\u00a0GB"));
  CHECK(memoryText(2.13e8) == QStringLiteral("210\u00a0MB"));
  CHECK(isNear(cellsShown(1.0), 1.0) && isNear(cellsShown(9876.0), 9876.0) && isNear(cellsShown(34321.0), 34000.0));
  CHECK(isNear(cellsShown(3.14e6), 3.1e6) && isNear(cellsShown(2.36e7), 2.4e7));
  QJsonObject estimate{{QStringLiteral("cells"), 3.14e6},   {QStringLiteral("cell_size"), 0.31},
                       {QStringLiteral("memory"), 7.1e8},   {QStringLiteral("device"), QStringLiteral("CPU")},
                       {QStringLiteral("seconds"), QJsonValue()}};
  // Each line is one lookup of one sentence, the cells with their plural
  // forms (mitcad#6973); the cell size and its unit stay on one line
  // (mitcad#6603).
  const QString cells = QStringLiteral("%Ln cell(s) of %1, %2 of memory [3100000]");
  {
    AskedTexts asked;
    CHECK(airflowEstimateLines(estimate, metric) ==
          QStringList({QStringLiteral("%L1 cell(s) of 0.31\u00a0mm, 710\u00a0MB of memory").arg(3100000),
                       QStringLiteral("Solved on CPU; the time is known after the first solve")}));
    CHECK(asked.take() ==
          QStringList({cells, QStringLiteral("Solved on %1; the time is known after the first solve")}));
    estimate.insert(QStringLiteral("seconds"), 300.0);
    CHECK(airflowEstimateLines(estimate, metric).last() == QStringLiteral("At most 5\u00a0min on CPU"));
    CHECK(asked.take() == QStringList({cells, QStringLiteral("At most %1 on %2")}));
    estimate.insert(QStringLiteral("seconds"), 0.4);
    CHECK(airflowEstimateLines(estimate, metric).last() == QStringLiteral("Less than a second on CPU"));
    CHECK(asked.take() == QStringList({cells, QStringLiteral("Less than a second on %1")}));
    // More than Qt's plural forms can count.
    estimate.insert(QStringLiteral("cells"), 3.0e9);
    CHECK(airflowEstimateLines(estimate, metric).first().startsWith(QStringLiteral("More than ")));
    CHECK(asked.take().value(0) == QStringLiteral("More than %Ln cell(s) of %1, %2 of memory [2000000000]"));
  }
  CHECK(airflowEstimateLines({}, metric).isEmpty());

  // Before the fluid moves there is nothing to say of it.
  CHECK(airflowSolvingText(QStringLiteral("Wind"), {}, metric).isEmpty());
  const QString progress =
      airflowSolvingText(
          QStringLiteral("Wind"), {{QStringLiteral("travel"), 12.3}, {QStringLiteral("seconds_left"), 180.0}}, metric);
  CHECK(progress.startsWith(QStringLiteral("Solving Wind: the flow has traveled 12 body length")));
  CHECK(progress.endsWith(QStringLiteral(", at most 3\u00a0min left")));

  QJsonObject airflow{{QStringLiteral("ended"), QStringLiteral("settled")}, {QStringLiteral("settled"), true},
                      {QStringLiteral("spread"), 0.004},                      {QStringLiteral("drag"), 0.000264},
                      {QStringLiteral("checked"), false},                     {QStringLiteral("cells"), 34000},
                      {QStringLiteral("device"), QStringLiteral("CPU")}};
  CHECK(airflowEndText(airflow) == QStringLiteral("The drag settled: its last averages differ by 0.4\u00a0%."));
  CHECK(airflowLog(QStringLiteral("Airflow1"), airflow) ==
        QStringLiteral("Simulation airflow of Airflow1: settled, drag 0.000264 N, not checked, 34000 cells on CPU"));
  airflow.insert(QStringLiteral("ended"), QStringLiteral("longest"));
  airflow.insert(QStringLiteral("settled"), false);
  CHECK(airflowEndText(airflow) ==
        QStringLiteral("The drag had not settled when the solve ended: its last averages differ by 0.4\u00a0%."));
  airflow.insert(QStringLiteral("ended"), QStringLiteral("stopped"));
  CHECK(airflowEndText(airflow).startsWith(QStringLiteral("The solve was stopped")));
  airflow.insert(QStringLiteral("ended"), QStringLiteral("running"));
  CHECK(airflowEndText(airflow).startsWith(QStringLiteral("The flow so far")));

  const QuantityUnit speed{QStringLiteral("m/s"), 1.0};
  const QuantityUnit pressure{QStringLiteral("Pa"), 1.0};
  CHECK(airProbeText(QStringLiteral("P1"), {{QStringLiteral("air_speed"), 12.3}, {QStringLiteral("pressure"), -14.2}},
                     speed, pressure) == QStringLiteral("P1: 12.3\u00a0m/s, -14.2\u00a0Pa"));
  CHECK(airProbeText(QStringLiteral("P2"), {{QStringLiteral("outside"), true}}, speed, pressure)
            .startsWith(QStringLiteral("P2: in a body")));
}

} // namespace

int airflowResultsTests() {
  failures = 0;
  // The numbers in words with a decimal point, whatever the machine's locale.
  const QLocale before;
  QLocale::setDefault(QLocale::c());
  lineTests();
  dotTests();
  vortexTests();
  windTests();
  captionTests();
  probeTests();
  wordTests();
  QLocale::setDefault(before);
  return failures;
}
MITCAD_UNIT_TEST(airflowResultsTests);
