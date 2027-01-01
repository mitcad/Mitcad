// SPDX-License-Identifier: MIT
// A static study's range over an Aircraft Load's flight and a size of the
// design (mitcad#8144, simulate/FlowStudy.hpp): the answer of simulation_range
// as a table with its numbers by load case in words, and as a chart of a
// number over the first value with a line for each value of the second.
#include "UnitTests.hpp"
#include "framework/NoteChart.hpp"
#include "framework/NoteTable.hpp"
#include "simulate/FlowStudy.hpp"
#include "simulate/SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <QJsonDocument>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "static_range.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::simulate;

FlowComparison range(const char* json) {
  return FlowComparison(QJsonDocument::fromJson(QByteArray(json)).object(), QStringLiteral("static"));
}

QString plain(QString text) { return text.replace(QChar(0x00A0), QLatin1Char(' ')); }

bool at(const QPointF& point, double x, double y) {
  return std::abs(point.x() - x) < 1e-9 && std::abs(point.y() - y) < 1e-9;
}

// Two angles by two thicknesses, the last step not built.
void angleBySizeTests() {
  const FlowComparison steps = range(R"json({"study": "Static1", "solved": true, "ended": "done", "steps": 4,
    "range": [{"parameter": "Aircraft1.angle", "first": 0, "last": 5, "steps": 2},
              {"parameter": "Thickness", "first": 2, "last": 3, "steps": 2}],
    "rows": [{"step": 1, "values": {"Aircraft1.angle": 0, "Thickness": 2}, "texts": {"Aircraft1.angle": "0°", "Thickness": "2 mm"}},
             {"step": 2, "values": {"Aircraft1.angle": 0, "Thickness": 3}, "texts": {"Aircraft1.angle": "0°", "Thickness": "3 mm"}},
             {"step": 3, "values": {"Aircraft1.angle": 5, "Thickness": 2}, "texts": {"Aircraft1.angle": "5°", "Thickness": "2 mm"}},
             {"step": 4, "values": {"Aircraft1.angle": 5, "Thickness": 3}, "texts": {"Aircraft1.angle": "5°", "Thickness": "3 mm"},
              "failure": "Loft1 failed"}],
    "parameters": [{"name": "Aircraft1.angle", "values": [0, 0, 5, null], "texts": ["0°", "0°", "5°", null]},
                   {"name": "Thickness", "values": [2, 3, 2, null], "texts": ["2 mm", "3 mm", "2 mm", null]}],
    "numbers": [{"name": "Cruise.max_displacement", "unit": "mm", "values": [1.5, 0.5, 6, null]},
                {"name": "Cruise.max_von_mises", "unit": "MPa", "values": [10, 5, 40, null]},
                {"name": "Aircraft1.load_factor", "unit": "", "values": [1, 1, 4, null]}],
    "curves": []})json");
  const Units metric = unitsFor(QStringLiteral("mm"));
  CHECK(plain(mitcad::tableLog(steps.table(metric, 1))) ==
        QStringLiteral("0°, 2 mm | 0°, 3 mm (best) | 5°, 2 mm | 5°, 3 mm; "
                       "Aircraft1: Angle of attack: 0° | 0° | 5° | –; Thickness: 2 mm | 3 mm | 2 mm | –; "
                       "Cruise: Largest displacement: 1.50 mm | 0.500 mm | 6.00 mm | –; "
                       "Cruise: Largest von Mises stress: 10.0 MPa | 5.00 MPa | 40.0 MPa | –; "
                       "Aircraft1: Load factor: 1.00 | 1.00 | 4.00 | –"));
  CHECK(steps.rowFailure(3) == QStringLiteral("Loft1 failed"));

  // A chart for each number: it has no curves of its own.
  const std::vector<FlowCurveChoice> curves = steps.curves();
  CHECK(curves.size() == 3 && curves.at(1).label == QStringLiteral("Cruise: Largest von Mises stress"));
  CHECK(steps.chartLines() == 2 && steps.overSecond() == QStringLiteral("Thickness"));
  const mitcad::NoteChart chart = steps.chart(QStringLiteral("Cruise.max_displacement"), metric);
  CHECK(chart.xTitle == QStringLiteral("Aircraft1: Angle of attack (°)"));
  CHECK(chart.yTitle == QStringLiteral("Cruise: Largest displacement (mm)"));
  CHECK(chart.series.size() == 2);
  if (chart.series.size() == 2) {
    const mitcad::NoteChartSeries& thin = chart.series.front();
    CHECK(thin.name == QStringLiteral("2 mm") && thin.points.size() == 2);
    CHECK(thin.points.size() == 2 && at(thin.points.front(), 0.0, 1.5) && at(thin.points.back(), 5.0, 6.0));
    // The failed step has no point.
    CHECK(chart.series.back().name == QStringLiteral("3 mm") && chart.series.back().points.size() == 1);
  }
}

// A speed alone in an inch design: one line without a name, in ft/s and psi.
void inchTests() {
  const FlowComparison steps = range(R"json({"study": "Static1", "solved": true, "ended": "done", "steps": 2,
    "range": [{"parameter": "Aircraft1.speed", "first": 3.048, "last": 6.096, "steps": 2}],
    "rows": [{"step": 1, "values": {"Aircraft1.speed": 3.048}, "texts": {"Aircraft1.speed": "3.048 m/s"}},
             {"step": 2, "values": {"Aircraft1.speed": 6.096}, "texts": {"Aircraft1.speed": "6.096 m/s"}}],
    "parameters": [{"name": "Aircraft1.speed", "values": [3.048, 6.096], "texts": ["3.048 m/s", "6.096 m/s"]}],
    "numbers": [{"name": "Cruise.max_displacement", "unit": "mm", "values": [25.4, 50.8]}], "curves": []})json");
  const Units inch = unitsFor(QStringLiteral("in"));
  const mitcad::NoteChart chart = steps.chart(QStringLiteral("Cruise.max_displacement"), inch);
  CHECK(chart.xTitle == QStringLiteral("Aircraft1: Speed (ft/s)"));
  CHECK(chart.series.size() == 1 && chart.series.front().name.isEmpty());
  CHECK(chart.series.size() == 1 && at(chart.series.front().points.back(), 20.0, 2.0));
  CHECK(plain(mitcad::tableLog(steps.table(inch))).contains(QStringLiteral("Aircraft1: Speed: 10 ft/s | 20 ft/s")));
  CHECK(steps.overSecond().isEmpty());
}

void kindTests() {
  CHECK(listsParameters(QStringLiteral("static")) && !listsParameters(QStringLiteral("modal")));
  // A setting of a load is none of its numbers.
  CHECK(flowName(QStringLiteral("loads.Rotation1.speed"), QStringLiteral("static")) !=
        QStringLiteral("loads.Rotation1: Speed"));
  // Kept results alone have a table and no chart.
  const FlowComparison kept = range(R"json({"kind": "static", "present": "current",
    "rows": [{"name": null, "kept": false}],
    "numbers": [{"name": "mass", "unit": "kg", "values": [0.5]}]})json");
  CHECK(kept.curves().empty() && kept.chart(QString(), unitsFor(QStringLiteral("mm"))).isEmpty());
}

} // namespace

int staticRangeTests() {
  failures = 0;
  angleBySizeTests();
  inchTests();
  kindTests();
  return failures;
}
MITCAD_UNIT_TEST(staticRangeTests);
