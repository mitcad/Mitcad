// SPDX-License-Identifier: MIT
// The flow studies' shared logic (mitcad#6074, mitcad#6123,
// simulate/FlowStudy.hpp, simulate/FlowScene.hpp, framework/NoteTable.hpp):
// the kinds, the numbers in a metric and an inch design, a design
// parameter's kind by its unit, the answers of simulation_comparison and
// simulation_range as a table and a chart, a range's time in words, and what
// the view draws beside the bodies in the log's words.
#include "AskedTexts.hpp"
#include "UnitTests.hpp"
#include "framework/NoteChart.hpp"
#include "framework/NoteTable.hpp"
#include "simulate/FlowScene.hpp"
#include "simulate/FlowStudy.hpp"
#include "simulate/SimulationResults.hpp"
#include "simulate/SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "flow_study.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::simulate;

bool nearly(double a, double b) { return std::abs(a - b) <= 1e-9 * std::max(1.0, std::abs(b)); }

QJsonObject parsed(const char* json) { return QJsonDocument::fromJson(QByteArray(json)).object(); }

// A text with the no-break spaces before its units as plain ones.
QString plain(QString text) { return text.replace(QChar(0x00A0), QLatin1Char(' ')); }

const Units& metric() {
  static const Units units = unitsFor(QStringLiteral("mm"));
  return units;
}

const Units& inch() {
  static const Units units = unitsFor(QStringLiteral("in"));
  return units;
}

QString shown(const char* name, double value, const char* unit, const Units& units, const char* kind = "") {
  return plain(flowText(QString::fromLatin1(name), value, QString::fromUtf8(unit), units, QString::fromLatin1(kind)));
}

void kindTests() {
  CHECK(flowKinds().size() == 4);
  CHECK(isFlowKind(QStringLiteral("propeller")) && !isFlowKind(QStringLiteral("static")) && !isFlowKind(QString()));
  // With no bodies picked: the air flows round a wing that is only its
  // structure's reference, and the structure carries the load in its place.
  const auto taken = [](const char* kind, bool mesh, bool reference) {
    return takesUnpicked(QString::fromLatin1(kind), mesh, reference);
  };
  CHECK(taken("aerodynamics", false, true) && taken("airflow", true, false));
  CHECK(taken("static", false, false) && !taken("static", false, true) && !taken("static", true, false));
  // An airflow waits for Solve.
  CHECK(solvesAtOnce(QStringLiteral("propeller")) && solvesAtOnce(QStringLiteral("pump")));
  CHECK(!solvesAtOnce(QStringLiteral("airflow")) && !solvesAtOnce(QStringLiteral("static")));
  // Every length and angle unit a parameter may have.
  for (const char* unit : {"um", "mm", "cm", "m", "km", "in", "ft", "yd", "mi", "mil"}) {
    CHECK(parameterKind(QString::fromLatin1(unit)) == ParameterKind::Length);
  }
  for (const char* unit : {"rad", "deg", "grad"}) {
    CHECK(parameterKind(QString::fromLatin1(unit)) == ParameterKind::Angle);
  }
  CHECK(parameterKind(QString()) == ParameterKind::Number);
  CHECK(parameterKind(QStringLiteral("Text")) == ParameterKind::None);
  CHECK(parameterKind(QStringLiteral("mm^2")) == ParameterKind::None);
}

void unitTests() {
  CHECK(shown("thrust", 6.734, "N", metric()) == QStringLiteral("6.73 N"));
  CHECK(shown("rotation_speed", 2950.0, "rpm", metric()) == QStringLiteral("2950 rpm"));
  CHECK(shown("thrust", 9.996, "N", metric()) == QStringLiteral("10.0 N"));
  CHECK(shown("thrust", 0.0, "N", metric()) == QStringLiteral("0 N"));
  CHECK(shown("angle_of_attack", 4.5, "°", metric()) == QStringLiteral("4.50°"));
  CHECK(shown("thrust", std::numeric_limits<double>::quiet_NaN(), "N", metric()) == QStringLiteral("–"));
  // A share from 0 to 1 in percent; a pump's efficiency comes in percent.
  CHECK(shown("efficiency", 0.5307, "", metric()) == QStringLiteral("53.1 %"));
  CHECK(shown("efficiency", 54.9, "%", metric()) == QStringLiteral("54.9 %"));
  // A pump's power in kW, a propeller's in W.
  CHECK(shown("shaft_power", 8628.0, "W", metric(), "pump") == QStringLiteral("8.63 kW"));
  CHECK(shown("power", 75.52, "W", metric(), "propeller") == QStringLiteral("75.5 W"));
  // An inch design's units, by their exact definitions.
  CHECK(shown("thrust", 4.4482216152605, "N", inch()) == QStringLiteral("1.00 lbf"));
  CHECK(shown("shaft_power", 745.69987158227, "W", inch(), "pump") == QStringLiteral("1.00 hp"));
  CHECK(shown("flight_speed", 3.048, "m/s", inch()) == QStringLiteral("10.0 ft/s"));
  CHECK(shown("head", 3.048, "m", inch()) == QStringLiteral("10.0 ft"));
  CHECK(shown("throat_area", 645.16, "mm²", inch()) == QStringLiteral("1.00 in²"));
  CHECK(shown("flow", 0.2271247, "m³/h", inch()) == QStringLiteral("1.00 gpm"));
  CHECK(shown("pressure_rise", 0.0689475729, "bar", inch()) == QStringLiteral("1.00 psi"));
  CHECK(shown("temperature", 20.0, "°C", inch()) == QStringLiteral("68.0 °F"));
  CHECK(nearly(toModel(toShown(12.5, flowUnit(QStringLiteral("m/s"), inch())), flowUnit(QStringLiteral("m/s"), inch())),
              12.5));
  // A loudspeaker's (mitcad#7998): litres and a panel's speed.
  CHECK(shown("volume", 28.316846592, "L", inch()) == QStringLiteral("1.00 ft³"));
  CHECK(shown("panel_speed", 25.4, "mm/s", inch()) == QStringLiteral("1.00 in/s"));
  CHECK(listsParameters(QStringLiteral("loudspeaker")) && !isFlowKind(QStringLiteral("loudspeaker")));
  // Names in words; an unknown one readable.
  CHECK(flowName(QStringLiteral("shaft_power")) == QStringLiteral("Shaft power"));
  CHECK(flowName(QStringLiteral("flow")) == QStringLiteral("Best flow"));
  CHECK(flowName(QStringLiteral("flow"), QStringLiteral("over")) == QStringLiteral("Flow"));
  CHECK(flowName(QStringLiteral("some_new_number")) == QStringLiteral("Some new number"));
}

// A kept result and the present one, solved at different rotation speeds.
QJsonObject comparison() {
  return parsed(R"json({"study": "Propeller1", "kind": "propeller", "present": "current",
    "rows": [{"name": "Pitch 150", "kept": true, "warnings": ["Low Reynolds number."]},
             {"name": null, "kept": false, "warnings": ["Low Reynolds number.", "Stalled."]}],
    "parameters": [{"name": "Pitch", "values": [150, 120], "texts": ["150 mm", "120 mm"], "differs": true}],
    "settings": [{"name": "rotation_speed", "unit": "rpm", "values": [6000, 5000], "differs": true},
                 {"name": "flight_speed", "unit": "m/s", "values": [2, 2], "differs": false}],
    "settings_differ": true,
    "numbers": [{"name": "thrust", "unit": "N", "values": [6.73, 4.1]},
                {"name": "efficiency", "unit": "", "values": [0.5, null]}],
    "curves": [{"name": "thrust", "unit": "N", "over": "flight_speed", "over_unit": "m/s",
                "lines": [{"x": [0, 10, 20], "y": [7, 5, 0]}, {"x": [0, 10], "y": [5, 0]}]},
               {"name": "power", "unit": "W", "over": "flight_speed", "over_unit": "m/s",
                "lines": [{"x": [0, 10], "y": [80, 70]}, null]}]})json");
}

void comparisonTests() {
  const FlowComparison compared(comparison());
  CHECK(compared.rows() == 2 && compared.presentRow() == 1 && compared.present() == QStringLiteral("current"));
  CHECK(compared.rowName(0) == QStringLiteral("Pitch 150") && compared.rowName(1) == QStringLiteral("Now"));
  CHECK(plain(mitcad::tableLog(compared.table(metric()))) ==
        QStringLiteral("Pitch 150 | Now; Pitch: 150 mm | 120 mm; ≠ Rotation speed: 6000 rpm | 5000 rpm; "
                       "Thrust: 6.73 N | 4.10 N; Efficiency: 50.0 % | –"));
  CHECK(compared.differingSettings() == QStringList{QStringLiteral("Rotation speed")});
  // Each warning once.
  CHECK(compared.warnings().size() == 2);
  CHECK(compared.numberNames() == (QStringList{QStringLiteral("thrust"), QStringLiteral("efficiency")}));
  // A number a row does not have is left out of its lines.
  CHECK(compared.numberLines(0, metric()).size() == 2 && compared.numberLines(1, metric()).size() == 1);
  CHECK(compared.numberLines(-1, metric()).empty() && compared.numberLines(5, metric()).empty());

  const std::vector<FlowCurveChoice> curves = compared.curves();
  CHECK(curves.size() == 2 && curves.front().label == QStringLiteral("Thrust"));
  const mitcad::NoteChart chart = compared.chart(curves.front().key, metric());
  CHECK(chart.xTitle == QStringLiteral("Flight speed (m/s)") && chart.yTitle == QStringLiteral("Thrust (N)"));
  CHECK(chart.series.size() == 2 && chart.series.front().name == QStringLiteral("Pitch 150"));
  // The operating point on the curve: the flight speed set, the thrust there.
  CHECK(chart.series.back().marks.size() == 1 && nearly(chart.series.back().marks.front().x(), 2.0) &&
        nearly(chart.series.back().marks.front().y(), 4.1));
  CHECK(mitcad::chartLog(chart).startsWith(
      QStringLiteral("Flight speed (m/s) / Thrust (N): curves Pitch 150, Now; 5 points")));
  // One row alone needs no legend; a curve a row does not have is left out.
  const mitcad::NoteChart alone = compared.chart(curves.front().key, metric(), 1);
  CHECK(alone.series.size() == 1 && alone.series.front().name.isEmpty());
  CHECK(compared.chart(curves.back().key, metric()).series.size() == 1);
  // An unknown key gives the first curve; an inch design its units.
  CHECK(compared.chart(QStringLiteral("none|none"), metric()).yTitle == QStringLiteral("Thrust (N)"));
  CHECK(compared.chart(curves.front().key, inch()).yTitle == QStringLiteral("Thrust (lbf)"));

  const FlowComparison none{QJsonObject()};
  CHECK(none.isEmpty() && none.table(metric()).isEmpty() && none.chart(QString(), metric()).isEmpty());
  CHECK(none.presentRow() == -1 && none.curves().empty());
}

// Two numbers that are a range's ends stand on one line.
void rangeNumberTests() {
  const FlowComparison pump(parsed(R"json({"kind": "pump", "present": "current", "rows": [{"name": null, "kept": false}],
    "numbers": [{"name": "npsh_low", "unit": "m", "values": [1.4]}, {"name": "npsh_high", "unit": "m", "values": [3.1]},
                {"name": "flow_low", "unit": "m³/h", "values": [28]}]})json"));
  CHECK(plain(mitcad::tableLog(pump.table(metric()))) ==
        QStringLiteral("Now; NPSH: 1.40 to 3.10 m; Best flow, lowest: 28.0 m³/h"));
  const std::vector<QStringList> lines = pump.numberLines(0, metric());
  CHECK(lines.size() == 2 && plain(lines.front().value(1)) == QStringLiteral("1.40 to 3.10 m"));
}

void rangeTests() {
  // Three steps, the second failed, the third the best.
  const FlowComparison steps(parsed(R"json({"study": "Propeller1", "solved": true, "ended": "done", "steps": 3,
    "rows": [{"step": 1, "values": {"Pitch": 120}, "texts": {"Pitch": "120 mm"}, "failure": null},
             {"step": 2, "values": {"Pitch": 135}, "texts": {"Pitch": "135 mm"}, "failure": "Loft1 failed"},
             {"step": 3, "values": {"Pitch": 150}, "texts": {"Pitch": "150 mm"}, "failure": null}],
    "parameters": [{"name": "Pitch", "values": [120, null, 150], "texts": ["120 mm", null, "150 mm"]}],
    "numbers": [{"name": "thrust", "unit": "N", "values": [5.1, null, 6.7]}]})json"),
                             QStringLiteral("propeller"));
  CHECK(steps.rows() == 3 && steps.presentRow() == -1 && steps.present().isEmpty());
  CHECK(steps.rowName(1) == QStringLiteral("135 mm") && steps.rowFailure(1) == QStringLiteral("Loft1 failed"));
  CHECK(steps.rowFailure(0).isEmpty());
  CHECK(plain(mitcad::tableLog(steps.table(metric(), 2))) ==
        QStringLiteral("120 mm | 135 mm | 150 mm (best); Pitch: 120 mm | – | 150 mm; Thrust: 5.10 N | – | 6.70 N"));

  CHECK(durationText(0.4) == QStringLiteral("less than a second"));
  // A number and its unit stay on one line (mitcad#6612).
  CHECK(durationText(12.3) == QStringLiteral("12\u00a0s"));
  CHECK(durationText(200.0) == QStringLiteral("3\u00a0min"));
  CHECK(durationText(4800.0) == QStringLiteral("1\u00a0h\u00a020\u00a0min"));
  // The answers outside the checks: a raw string in a macro's argument is
  // not read alike by every compiler.
  const QJsonObject timed = parsed(R"({"steps": 5, "seconds": 12})");
  const QJsonObject untimed = parsed(R"({"steps": 5, "seconds": null})");
  const QJsonObject quick = parsed(R"({"steps": 5, "seconds": 0.4})");
  // Each text is one lookup of one sentence (mitcad#6973).
  AskedTexts asked;
  CHECK(rangeEstimateText(timed) == QStringLiteral("5 step(s), about 12\u00a0s"));
  CHECK(asked.take() == QStringList{QStringLiteral("%n step(s), about %1 [5]")});
  CHECK(rangeEstimateText(untimed) == QStringLiteral("5 step(s)"));
  CHECK(asked.take() == QStringList{QStringLiteral("%n step(s) [5]")});
  CHECK(rangeEstimateText(quick) == QStringLiteral("5 step(s), less than a second"));
  CHECK(asked.take() == QStringList{QStringLiteral("%n step(s), less than a second [5]")});
  CHECK(rangeEstimateText(QJsonObject()).isEmpty());
  CHECK(rangeAddsText(5, {QStringLiteral("Pitch"), QStringLiteral("Blades")}) ==
        QStringLiteral("5 step(s). Solve Range also adds Pitch, Blades to the study's design parameters."));
  CHECK(asked.take() ==
        QStringList{QStringLiteral("%n step(s). Solve Range also adds %1 to the study's design parameters. [5]")});
  const QString study = QStringLiteral("Propeller1");
  const QJsonObject second = parsed(R"({"steps": 5, "done": 1, "seconds_left": 12})");
  const QJsonObject nearEnd = parsed(R"({"steps": 5, "done": 4, "seconds_left": 0.4})");
  const QJsonObject ending = parsed(R"({"steps": 5, "done": 5})");
  CHECK(rangeSolvingText(study, second) ==
        QStringLiteral("Solving Propeller1's range: step 2 of 5, about 12\u00a0s left"));
  CHECK(asked.take() == QStringList{QStringLiteral("Solving %1's range: step %2 of %3, about %4 left")});
  CHECK(rangeSolvingText(study, nearEnd) ==
        QStringLiteral("Solving Propeller1's range: step 5 of 5, less than a second left"));
  CHECK(asked.take() == QStringList{QStringLiteral("Solving %1's range: step %2 of %3, less than a second left")});
  // The last step stays the last one while it ends.
  CHECK(rangeSolvingText(study, ending) == QStringLiteral("Solving Propeller1's range: step 5 of 5"));
  CHECK(asked.take() == QStringList{QStringLiteral("Solving %1's range: step %2 of %3")});
}

void sceneTests() {
  ResultsMesh mesh;
  CHECK(mesh.empty() && !mesh.hasScale());
  CHECK(mesh.scene.log(QStringLiteral("Pump1")) == QStringLiteral("Simulation scene: none"));
  FlowArrow arrow;
  arrow.to = {0.0, 0.0, 10.0};
  arrow.caption = QStringLiteral("Inlet 24°");
  mesh.scene.arrows.push_back(arrow);
  arrow.reference = true;
  arrow.caption = QString();
  mesh.scene.arrows.push_back(arrow);
  mesh.scene.title = QStringLiteral("Liquid relative to a blade");
  mesh.scene.legend = {QStringLiteral("Inlet: 10.4 m/s")};
  // A scene alone is a result in the view, without a color scale; the
  // blade's own direction is no arrow of the flow.
  CHECK(!mesh.empty() && !mesh.hasScale());
  CHECK(mesh.scene.log(QStringLiteral("Pump1")) ==
        QStringLiteral("Simulation scene: Pump1 1 arrows [Inlet 24°], 0 lines, 0 marks"));
  mesh.rigid = true;
  const LegendText legend = legendText(mesh);
  CHECK(legend.title == QStringLiteral("Liquid relative to a blade") && legend.low.isEmpty() && legend.high.isEmpty());
  CHECK(legend.scene == mesh.scene.legend);
  FlowLine line;
  line.points = {{0.0, 0.0, 0.0}, {1.0, 0.0, 0.0}};
  mesh.scene.lines.push_back(line);
  CHECK(!mesh.hasScale());
  mesh.scene.lines.back().values = {1.0, 2.0};
  CHECK(mesh.hasScale());

  // A third of the body for the most, never shorter than a tenth of it.
  CHECK(nearly(arrowLength(5.0, 5.0, 300.0), 100.0) && nearly(arrowLength(0.1, 5.0, 300.0), 30.0));
  CHECK(arrowLength(5.0, 0.0, 300.0) == 0.0 && arrowLength(5.0, 5.0, 0.0) == 0.0);
}

} // namespace

int flowStudyTests() {
  failures = 0;
  kindTests();
  unitTests();
  comparisonTests();
  rangeNumberTests();
  rangeTests();
  sceneTests();
  return failures;
}
MITCAD_UNIT_TEST(flowStudyTests);
