// SPDX-License-Identifier: MIT
// A line chart in a panel's note row (mitcad#3354, framework/NoteChart.hpp):
// round ticks covering the values, their texts, the axes from zero, the
// points' places in the plot and the log line; and the Simulate workspace's
// load–displacement chart and tensile strength lines
// (simulate/NonlinearSteps.hpp).
#include "UnitTests.hpp"
#include "framework/NoteChart.hpp"
#include "simulate/NonlinearSteps.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>
#include <utility>
#include <vector>

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QRectF>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "note_chart.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool nearlyEqual(double a, double b) { return std::abs(a - b) < 1e-9 * std::max(1.0, std::abs(b)); }

bool sameTicks(const std::vector<double>& ticks, const std::vector<double>& expected) {
  if (ticks.size() != expected.size()) {
    return false;
  }
  for (size_t i = 0; i < ticks.size(); ++i) {
    if (!nearlyEqual(ticks[i], expected[i])) {
      return false;
    }
  }
  return true;
}

} // namespace

int noteChartTests() {
  failures = 0;
  using mitcad::chartAxes;
  using mitcad::chartLog;
  using mitcad::chartPlace;
  using mitcad::chartTicks;
  using mitcad::chartTickText;
  using mitcad::NoteChart;

  // Round steps of 1, 2 or 5 times a power of ten, covering the range.
  CHECK(sameTicks(chartTicks(0.0, 100.0, 6), {0.0, 20.0, 40.0, 60.0, 80.0, 100.0}));
  CHECK(sameTicks(chartTicks(0.0, 0.37, 6), {0.0, 0.1, 0.2, 0.3, 0.4}));
  CHECK(sameTicks(chartTicks(0.0, 1.3, 6), {0.0, 0.5, 1.0, 1.5}));
  // Steps of 2 would be 7 ticks (-4 to 8), more than the 6 asked for.
  CHECK(sameTicks(chartTicks(-3.0, 7.0, 6), {-5.0, 0.0, 5.0, 10.0}));
  for (const auto& [low, high] : std::vector<std::pair<double, double>>{{0.0, 0.0123}, {0.0, 37.5}, {-1.2, 0.0}}) {
    const std::vector<double> ticks = chartTicks(low, high, 6);
    CHECK(ticks.size() >= 2 && ticks.size() <= 6);
    CHECK(ticks.front() <= low && ticks.back() >= high);
  }
  // No range: from zero to the value; nothing at all: 0 to 1.
  CHECK(sameTicks(chartTicks(0.0, 0.0, 6), {0.0, 1.0}));
  CHECK(chartTicks(2.5, 2.5, 6).front() == 0.0 && chartTicks(2.5, 2.5, 6).back() >= 2.5);
  CHECK(sameTicks(chartTicks(std::nan(""), 1.0, 6), {0.0, 1.0}));

  // A tick's text as short as its step needs; no "-0".
  CHECK(chartTickText(0.25, 0.25) == QStringLiteral("0.25"));
  CHECK(chartTickText(1.5, 0.5) == QStringLiteral("1.5"));
  CHECK(chartTickText(120.0, 20.0) == QStringLiteral("120"));
  CHECK(chartTickText(-1e-17, 0.1) == QStringLiteral("0.0"));

  // The axes from zero; a point's place: x left to right, y bottom to top.
  NoteChart chart;
  chart.xTitle = QStringLiteral("Displacement (mm)");
  chart.yTitle = QStringLiteral("Load (%)");
  chart.points = {{0.0, 0.0}, {0.2, 50.0}, {0.5, 100.0}};
  const mitcad::ChartAxes axes = chartAxes(chart, 6);
  CHECK(axes.x.front() == 0.0 && axes.x.back() >= 0.5);
  CHECK(sameTicks(axes.y, {0.0, 20.0, 40.0, 60.0, 80.0, 100.0}));
  const QRectF plot(10.0, 20.0, 200.0, 100.0);
  const QPointF origin = chartPlace(QPointF(0.0, 0.0), axes, plot);
  CHECK(nearlyEqual(origin.x(), 10.0) && nearlyEqual(origin.y(), 120.0));
  const QPointF top = chartPlace(QPointF(axes.x.back(), 100.0), axes, plot);
  CHECK(nearlyEqual(top.x(), 210.0) && nearlyEqual(top.y(), 20.0));
  CHECK(chartLog(chart) == QStringLiteral("Displacement (mm) / Load (%): 3 points, x 0 to 0.5, y 0 to 100"));
  CHECK(chartLog(NoteChart()) == QStringLiteral(" / : no points"));
  CHECK(NoteChart().isEmpty() && !chart.isEmpty());

  // A logarithmic chart (mitcad#6150): its axes from the values, 1, 2 and 5
  // times powers of ten or, over many of them, whole powers; places by the
  // logarithm.
  CHECK(sameTicks(mitcad::chartLogTicks(121.0, 400.0, 6), {100.0, 200.0, 500.0}));
  CHECK(sameTicks(mitcad::chartLogTicks(1e3, 1e7, 6), {1e3, 1e4, 1e5, 1e6, 1e7}));
  CHECK(sameTicks(mitcad::chartLogTicks(1.0, 1e7, 6), {1.0, 1e2, 1e4, 1e6, 1e8}));
  CHECK(sameTicks(mitcad::chartLogTicks(100.0, 100.0, 6), {100.0, 1000.0}));
  CHECK(sameTicks(mitcad::chartLogTicks(0.0, 5.0, 6), {1.0, 10.0}));
  CHECK(mitcad::chartLogTickText(200.0) == QStringLiteral("200"));
  CHECK(mitcad::chartLogTickText(1e6) == QString::fromUtf8("10⁶"));
  CHECK(mitcad::chartLogTickText(2e4) == QString::fromUtf8("2·10⁴"));
  NoteChart powers;
  powers.logarithmic = true;
  powers.series = {{QStringLiteral("Part"), {{1e3, 100.0}, {1e5, 10.0}}, {{1e4, 1000.0}}}};
  CHECK(powers != chart);
  const mitcad::ChartAxes decades = chartAxes(powers, 6);
  CHECK(decades.logarithmic && decades.y.front() == 10.0 && nearlyEqual(decades.y.back(), 1000.0));
  const QPointF middle = chartPlace(QPointF(std::sqrt(decades.x.front() * decades.x.back()), 100.0), decades, plot);
  CHECK(nearlyEqual(middle.x(), 110.0) && nearlyEqual(middle.y(), 70.0));

  // Named marks (mitcad#6852): each name over its mark, else beside or under
  // it, on no other mark or name and inside the plot; the log has them.
  const std::vector<QRectF> names = mitcad::chartNamePlaces(
      {QPointF(60.0, 80.0), QPointF(66.0, 80.0), QPointF(205.0, 24.0), QPointF(120.0, 60.0)},
      {QSizeF(40.0, 10.0), QSizeF(40.0, 10.0), QSizeF(40.0, 10.0), QSizeF()}, plot);
  CHECK(names.size() == 4);
  CHECK(names[0].bottom() < 80.0 && nearlyEqual(names[0].center().x(), 60.0));
  CHECK(!names[1].isNull() && !names[1].intersects(names[0]) && !names[1].contains(QPointF(60.0, 80.0)));
  CHECK(!names[2].isNull() && plot.contains(names[2]) && !names[2].contains(QPointF(205.0, 24.0)));
  CHECK(names[3].isNull());
  // One wider than the plot has no place.
  CHECK(mitcad::chartNamePlaces({QPointF(60.0, 80.0)}, {QSizeF(400.0, 10.0)}, plot).front().isNull());
  NoteChart peaks;
  peaks.logarithmic = true;
  peaks.xTitle = QStringLiteral("Frequency (Hz)");
  peaks.yTitle = QStringLiteral("Acceleration (g)");
  mitcad::NoteChartSeries response;
  response.points = {{10.0, 5.0}, {209.0, 196.0}, {500.0, 3.0}};
  response.marks = {{209.0, 196.0}, {418.0, 8.0}, {450.0, 4.0}};
  response.markNames = QStringList{QStringLiteral("Mode 1"), QStringLiteral("Mode 2"), QString()};
  peaks.series = {response};
  CHECK(chartLog(peaks).startsWith(QStringLiteral("Frequency (Hz) / Acceleration (g): ")));
  CHECK(chartLog(peaks).endsWith(QStringLiteral("; marks Mode 1 at 209, Mode 2 at 418")));
  NoteChart unnamed = peaks;
  unnamed.series[0].markNames.clear();
  CHECK(unnamed != peaks);

  // An axis of frequencies (mitcad#7998): 1, 2 and 5 times powers of ten,
  // the level's own range beside it and not from zero.
  NoteChart level;
  level.frequencies = true;
  mitcad::NoteChartSeries sum;
  // A curve of a part of the range (Radiation from 50 Hz to 5 kHz) stands on
  // the whole axis all the same.
  sum.points = {{50.0, 70.0}, {200.0, 88.0}, {5000.0, 84.0}};
  level.series = {sum};
  const mitcad::ChartAxes frequencyAxes = mitcad::chartAxes(level, 5);
  CHECK(frequencyAxes.x == (std::vector<double>{20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000}));
  CHECK(frequencyAxes.y.front() > 0.0 && frequencyAxes.y.front() <= 70.0 && frequencyAxes.y.back() >= 88.0);
  const QRectF wide(0.0, 0.0, 300.0, 100.0);
  // 20 Hz to 20 kHz is three decades: 200 Hz a third of the way.
  CHECK(nearlyEqual(mitcad::chartPlace(QPointF(200.0, 80.0), frequencyAxes, wide).x(), 100.0));
  level.yRange = {60.0, 100.0};
  CHECK(mitcad::chartAxes(level, 5).y.front() == 60.0 && mitcad::chartAxes(level, 5).y.back() == 100.0);
  CHECK(mitcad::chartFrequencyText(20.0) == QStringLiteral("20"));
  CHECK(mitcad::chartFrequencyText(20000.0) == QStringLiteral("20k"));

  // A map's colors: its ends, halfway, and none without a value.
  mitcad::NoteChartMap map;
  map.low = -30.0;
  map.high = 0.0;
  map.colors = {QColor(0, 0, 0), QColor(200, 100, 50)};
  CHECK(map.color(-40.0, false) == QColor(0, 0, 0) && map.color(0.0, false) == QColor(200, 100, 50));
  CHECK(map.color(-15.0, true) == QColor(100, 50, 25));
  CHECK(!map.color(std::numeric_limits<double>::quiet_NaN(), false).isValid());

  // Load–Displacement's chart: from the unloaded start through every step,
  // the displacement in the shown unit, the load in %.
  const QJsonArray curve{
      QJsonObject{{QStringLiteral("factor"), 0.5}, {QStringLiteral("magnitude"), 0.127}},
      QJsonObject{{QStringLiteral("factor"), 1.0}, {QStringLiteral("magnitude"), 0.381}},
  };
  const NoteChart drawn = mitcad::simulate::curveChart(curve, {QStringLiteral("in"), 25.4});
  CHECK(drawn.xTitle == QStringLiteral("Displacement (in)") && drawn.yTitle == QStringLiteral("Load (%)"));
  CHECK(drawn.points.size() == 3);
  CHECK(drawn.points[0] == QPointF(0.0, 0.0));
  CHECK(nearlyEqual(drawn.points[1].x(), 0.005) && nearlyEqual(drawn.points[1].y(), 50.0));
  CHECK(nearlyEqual(drawn.points[2].x(), 0.015) && nearlyEqual(drawn.points[2].y(), 100.0));
  CHECK(mitcad::simulate::curveChart(QJsonArray(), {QStringLiteral("mm"), 1.0}).isEmpty());

  // The tensile strength against the largest stress, and the lowest factor.
  const QJsonObject resultsCase{
      {QStringLiteral("max_von_mises"), QJsonObject{{QStringLiteral("value"), 264.6825},
                                                    {QStringLiteral("tensile_strength"), 400.0}}},
      {QStringLiteral("min_tensile_factor"), QJsonObject{{QStringLiteral("value"), 1.51124}}},
  };
  const QStringList lines = mitcad::simulate::strengthLines(resultsCase, {QStringLiteral("MPa"), 1.0}, true);
  CHECK(lines.size() == 2);
  // A number and its unit stay on one line (mitcad#6612).
  CHECK(lines.value(0) == QStringLiteral("Largest von Mises stress 264.7\u00a0MPa: 66.2\u00a0% of the tensile strength "
                                         "there (400\u00a0MPa)"));
  CHECK(lines.value(1) == QStringLiteral("Lowest tensile strength over the stress: 1.51"));
  // Over the strength: at the largest pull of a tensile test the stress over
  // the section as it has become is R_m · eⁿ, 122 % for a mild steel (n 0.2).
  const QJsonObject pulled{
      {QStringLiteral("max_von_mises"), QJsonObject{{QStringLiteral("value"), 488.6},
                                                    {QStringLiteral("tensile_strength"), 400.0}}},
  };
  CHECK(mitcad::simulate::strengthLines(pulled, {QStringLiteral("MPa"), 1.0}, true).size() == 2);
  CHECK(mitcad::simulate::strengthLines(pulled, {QStringLiteral("MPa"), 1.0}, false).size() == 1);
  // None given (a material without a tensile strength): no lines.
  const QJsonObject without{
      {QStringLiteral("max_von_mises"), QJsonObject{{QStringLiteral("value"), 264.6825},
                                                    {QStringLiteral("tensile_strength"), QJsonValue()}}},
      {QStringLiteral("min_tensile_factor"), QJsonValue()},
  };
  CHECK(mitcad::simulate::strengthLines(without, {QStringLiteral("MPa"), 1.0}, true).isEmpty());
  return failures;
}

MITCAD_UNIT_TEST(noteChartTests);
