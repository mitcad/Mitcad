// SPDX-License-Identifier: MIT
// The flow studies' shared logic (mitcad#6074, mitcad#6123,
// simulate/FlowStudy.hpp, simulate/FlowScene.hpp, framework/NoteTable.hpp):
// the kinds, the numbers in a metric and an inch design, a design
// parameter's kind by its unit, the answers of simulation_comparison and
// simulation_range as a table and a chart, a range's time in words, and what
// the view draws beside the bodies in the log's words; External Flow Results'
// look of the streamlines with their arrowheads, and its charts of the pressure
// around a section and of a result along a path (mitcad#8145,
// simulate/AirflowCurves.hpp).
#include "AskedTexts.hpp"
#include "UnitTests.hpp"
#include "framework/NoteChart.hpp"
#include "framework/NoteTable.hpp"
#include "simulate/AirflowCurves.hpp"
#include "simulate/FlowScene.hpp"
#include "simulate/FlowStudy.hpp"
#include "simulate/SimulationResults.hpp"
#include "simulate/SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>
#include <optional>
#include <vector>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QPointF>
#include <QRectF>
#include <QSizeF>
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
  CHECK(flowKinds().size() == 6);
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
  CHECK(solvesAtOnce(QStringLiteral("wind_turbine")) && solvesAtOnce(QStringLiteral("fan")));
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
  // A wind turbine's (mitcad#8139): 550 lbf a second on a foot of its blade, and
  // the torque of a rotor that the wind turns the wrong way.
  CHECK(shown("power_per_length", 2446.52188839, "W/m", inch()) == QStringLiteral("1.00 hp/ft"));
  CHECK(shown("starting_torque", -0.0523, "N·m", metric()) == QStringLiteral("-0.0523 N·m"));
  CHECK(shown("head", 3.048, "m", inch()) == QStringLiteral("10.0 ft"));
  CHECK(shown("throat_area", 645.16, "mm²", inch()) == QStringLiteral("1.00 in²"));
  CHECK(shown("flow", 0.2271247, "m³/h", inch()) == QStringLiteral("1.00 gpm"));
  // A fan's air (mitcad#8138): cubic feet a minute and inches of water, where a
  // pump's water is in gallons and psi.
  CHECK(shown("flow", 1.69901079552, "m³/h", inch(), "fan") == QStringLiteral("1.00 cfm"));
  CHECK(shown("pressure", 24.908891, "Pa", inch(), "fan") == QStringLiteral("0.100 inH₂O"));
  CHECK(shown("pressure", 24.9, "Pa", metric(), "fan") == QStringLiteral("24.9 Pa"));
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

// The panel's look of the streamlines in the scene (mitcad#8145), and the
// arrowheads and pieces of the lines as a view shows them.
void lineLookTests() {
  // What an older display does not have is as the lines were always drawn.
  const FlowLineLook usual = airflowLineLook(QJsonObject());
  CHECK(usual.width == 1.5 && usual.opacity == 1.0 && !usual.arrows);
  const QJsonObject asked = parsed(R"({"thickness": 3, "opacity": 40, "arrows": true})");
  const QJsonObject beyond = parsed(R"({"thickness": 500, "opacity": 140})");
  FlowScene scene;
  scene.look = airflowLineLook(asked);
  CHECK(scene.look.width == 3.0 && nearly(scene.look.opacity, 0.4) && scene.look.arrows);
  CHECK(airflowLineLook(beyond).width == 10.0 && airflowLineLook(beyond).opacity == 1.0);
  FlowLine line;
  line.points = {{0.0, 50.0, 0.0}, {400.0, 50.0, 0.0}, {1000.0, 50.0, 0.0}};
  line.values = {0.0, 4.0, 10.0};
  scene.lines = {line};
  CHECK(scene.log(QStringLiteral("Flow1")) ==
        QStringLiteral("Simulation scene: Flow1 0 arrows, 1 lines, 0 marks, width 3, opacity 40 %, arrowheads"));

  // A head is wider than its line, however thick.
  CHECK(2.0 * flowHeadSize(1.5).radius > 1.5 && 2.0 * flowHeadSize(6.0).radius > 6.0);
  // Seen from above, `zoom` pixels to a mm.
  const auto from = [](double zoom) {
    return [zoom](const FlowPoint3& at) { return std::make_optional(QPointF(at[0] * zoom, at[1] * zoom)); };
  };
  const QSizeF view(1000.0, 200.0);
  const std::vector<FlowHead> heads = flowHeads(scene.lines, from(1.0), view, 100.0);
  CHECK(heads.size() == 10);
  CHECK(!heads.empty() && nearly(heads.front().at[0], 50.0) && nearly(heads.front().along[0], 1.0) &&
        nearly(heads.front().value, 0.5));
  // Zoomed out they stay as far apart in the view: half as many. Zoomed in only
  // what the view shows has some.
  CHECK(flowHeads(scene.lines, from(0.5), view, 100.0).size() == 5);
  CHECK(flowHeads(scene.lines, from(3.0), view, 100.0).size() == 10);
  // A line shorter than the spacing has one in its middle.
  const std::vector<FlowHead> shortOne = flowHeads(scene.lines, from(0.03), view, 100.0);
  CHECK(shortOne.size() == 1 && nearly(shortOne.front().at[0], 500.0));
  // Many lines side by side: no head nearer to another than half the spacing.
  for (int k = 1; k < 40; ++k) {
    FlowLine beside = line;
    for (FlowPoint3& point : beside.points) {
      point[1] += 2.0 * k;
    }
    scene.lines.push_back(beside);
  }
  const std::vector<FlowHead> many = flowHeads(scene.lines, from(1.0), view, 100.0);
  double nearest = 1e9;
  for (std::size_t a = 0; a < many.size(); ++a) {
    for (std::size_t b = 0; b < a; ++b) {
      nearest = std::min(nearest, std::hypot(many[a].at[0] - many[b].at[0], many[a].at[1] - many[b].at[1]));
    }
  }
  CHECK(many.size() > 10 && nearest >= 50.0);
  // Behind the eye there is nothing.
  CHECK(flowHeads(scene.lines, [](const FlowPoint3&) { return std::optional<QPointF>(); }, view, 100.0).empty());

  // Pieces that a view draws half a width longer at both ends just meet.
  const std::vector<FlowPiece> pieces = flowPieces(line, from(1.0), 6.0);
  CHECK(pieces.size() == 2 && nearly(pieces[0].from[0], 3.0) && nearly(pieces[0].to[0], 397.0) &&
        nearly(pieces[1].from[0], 403.0) && nearly(pieces[1].fromValue, 4.03));
}

// The two charts of External Flow Results from the model's answers.
void airflowCurveTests() {
  const QJsonObject wing = parsed(R"json({"study": "Flow1", "solved": true, "along_flow": true, "bodies": [
    {"name": "Wing", "lowest": {"pressure_coefficient": -1.234}, "highest": {"pressure_coefficient": 0.98},
     "sides": [{"side": "upper", "place": [0, 0.3, 0.5, 1], "pressure_coefficient": [0.98, -1.234, null, 0.1]},
               {"side": "lower", "place": [0, 1], "pressure_coefficient": [0.98, 0.1]}]}]})json");
  const ResultCurve section = airflowSectionCurve(wing);
  CHECK(section.chart.series.size() == 2 && section.chart.series[0].name == QStringLiteral("Upper side") &&
        section.chart.series[1].name == QStringLiteral("Lower side"));
  CHECK(section.text == QStringLiteral("Lowest -1.23, highest 0.98"));
  // The suction on top, the values as they are; a gap is no value.
  const mitcad::ChartAxes axes = mitcad::chartAxes(section.chart, 6);
  const QRectF plot(0.0, 0.0, 100.0, 100.0);
  CHECK(mitcad::chartPlace(QPointF(0.3, -1.234), axes, plot).y() < mitcad::chartPlace(QPointF(0.0, 0.98), axes, plot).y());
  CHECK(section.chart.gaps && std::isnan(section.chart.series[0].points[2].y()));
  CHECK(mitcad::chartLog(section.chart) == QStringLiteral("Place along the flow / Pressure coefficient: curves Upper "
                                                          "side, Lower side; 5 points, x 0 to 1, y 0.98 to -1.234"));
  CHECK(section.chart == airflowSectionCurve(wing).chart); // also with its gap: not drawn anew
  // Several bodies by their names, a plane that lies flat by its ways.
  QJsonObject several = wing;
  QJsonObject other = wing.value(QStringLiteral("bodies")).toArray().at(0).toObject();
  other.insert(QStringLiteral("name"), QStringLiteral("Mast"));
  QJsonArray sides = other.value(QStringLiteral("sides")).toArray();
  QJsonObject side = sides.at(0).toObject();
  side.insert(QStringLiteral("side"), QStringLiteral("-y"));
  sides.replace(0, side);
  other.insert(QStringLiteral("sides"), sides);
  QJsonArray bodies = wing.value(QStringLiteral("bodies")).toArray();
  bodies.append(other);
  several.insert(QStringLiteral("bodies"), bodies);
  const ResultCurve both = airflowSectionCurve(several);
  CHECK(both.chart.series.size() == 4 && both.chart.series[0].name == QStringLiteral("Wing: Upper side") &&
        both.chart.series[2].name == QStringLiteral("Mast: \u2212Y side"));
  CHECK(both.text.endsWith(QStringLiteral("Mast: Lowest -1.23, highest 0.98")));
  // No chart, and why in one line.
  const QJsonObject missed = parsed(R"({"solved": true, "along_flow": true, "bodies": []})");
  const QJsonObject square = parsed(R"({"solved": true, "along_flow": false, "bodies": []})");
  CHECK(airflowSectionCurve(missed).chart.isEmpty() &&
        airflowSectionCurve(missed).text == QStringLiteral("The section cuts no body."));
  CHECK(airflowSectionCurve(square).chart.isEmpty() && !airflowSectionCurve(square).text.isEmpty());
  CHECK(airflowSectionCurve(QJsonObject()).text.isEmpty());

  const QJsonObject along = parsed(R"json({"solved": true, "quantity": "air_speed", "unit": "m/s", "length": 50.8,
    "distance": [0, 25.4, 50.8], "points": [1, 2, 3, 4, 5, 6, 7, 8, 9], "values": [3.048, null, 6.096],
    "min": 3.048, "max": 6.096})json");
  const ResultCurve path = airflowPathCurve(along, inch());
  CHECK(path.chart.xTitle == QStringLiteral("Distance along the path (in)") &&
        path.chart.yTitle == QStringLiteral("Flow speed (ft/s)") && !path.chart.yTurned && path.chart.gaps);
  CHECK(path.chart.series.size() == 1 && nearly(path.chart.series[0].points[2].x(), 2.0) &&
        nearly(path.chart.series[0].points[2].y(), 20.0) && std::isnan(path.chart.series[0].points[1].y()));
  CHECK(plain(path.text) == QStringLiteral("Lowest 10 ft/s, highest 20 ft/s"));
  const QJsonObject inside = parsed(R"({"solved": true, "min": null, "max": null, "values": [null], "distance": [0]})");
  CHECK(airflowPathCurve(inside, metric()).chart.isEmpty() && !airflowPathCurve(inside, metric()).text.isEmpty());
  // The path in the view, its start marked.
  FlowScene scene;
  markPath(scene, along);
  CHECK(scene.path.size() == 3 && scene.marks.size() == 1 && scene.marks.front().at == scene.path.front());
  CHECK(scene.log(QStringLiteral("Flow1")) ==
        QStringLiteral("Simulation scene: Flow1 0 arrows, 0 lines, 1 marks [Start], path of 3 points"));
  FlowScene none;
  markPath(none, QJsonObject());
  CHECK(none.empty());
}

} // namespace

int flowStudyTests() {
  failures = 0;
  // The numbers in words with a decimal point, whatever the machine's locale.
  const QLocale before;
  QLocale::setDefault(QLocale::c());
  kindTests();
  unitTests();
  comparisonTests();
  rangeNumberTests();
  rangeTests();
  sceneTests();
  lineLookTests();
  airflowCurveTests();
  QLocale::setDefault(before);
  return failures;
}
MITCAD_UNIT_TEST(flowStudyTests);
