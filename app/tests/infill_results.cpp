// SPDX-License-Identifier: MIT
// An optimized infill in words (mitcad#6068, simulate/InfillResults.hpp):
// the Results panel's note, a running solve's progress, the log line and the
// legend's zones, from answers as the model gives them.
#include "UnitTests.hpp"
#include "simulate/InfillResults.hpp"
#include "simulate/SimulationResults.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "infill_results.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::simulate;

// The expected text with its no-break spaces written as underscores: a
// number and its unit stay on one line (mitcad#6595).
QString kept(const char* text) { return QString::fromUtf8(text).replace(QLatin1Char('_'), QChar(0x00A0)); }

QJsonArray zones() {
  return {QJsonObject{{QStringLiteral("density"), 15.0}, {QStringLiteral("share"), 0.52}},
          QJsonObject{{QStringLiteral("density"), 38.25}, {QStringLiteral("share"), 0.333}},
          QJsonObject{{QStringLiteral("density"), 70.0}, {QStringLiteral("share"), 0.147}}};
}

QJsonObject tried(int loops, const QString& outcome, bool chosen, double stiffness) {
  QJsonObject one{{QStringLiteral("wall_loops"), loops}, {QStringLiteral("outcome"), outcome}, {QStringLiteral("chosen"), chosen}};
  if (outcome == QStringLiteral("solved")) {
    one.insert(QStringLiteral("mean_density"), 21.44);
    one.insert(QStringLiteral("stiffness"), stiffness);
    one.insert(QStringLiteral("min_material_safety"), 2.1);
    one.insert(QStringLiteral("min_layer_safety"), 1.456);
  }
  return one;
}

QJsonObject optimised() {
  return {{QStringLiteral("wall_loops"), 3},
          {QStringLiteral("stopped"), false},
          {QStringLiteral("zones"), zones()},
          {QStringLiteral("stiffness_gain"), 0.18},
          {QStringLiteral("tried"), QJsonArray{tried(2, QStringLiteral("solved"), false, 1.1),
                                               tried(3, QStringLiteral("solved"), true, 1.18),
                                               tried(4, QStringLiteral("too_heavy"), false, 0.0),
                                               tried(5, QStringLiteral("no_interior"), false, 0.0)}},
          {QStringLiteral("uniform"), QJsonObject{{QStringLiteral("wall_loops"), 2},
                                                  {QStringLiteral("density"), 20.0},
                                                  {QStringLiteral("min_material_safety"), 2.0},
                                                  {QStringLiteral("min_layer_safety"), 1.6}}},
          {QStringLiteral("lower_safety"), QJsonArray{QStringLiteral("layer")}},
          {QStringLiteral("estimate"),
           QJsonObject{{QStringLiteral("zones"), QJsonObject{{QStringLiteral("mass"), 12.34},
                                                             {QStringLiteral("filament_length"), 4.06}}}}}};
}

void zoneTests() {
  const auto read = infillZones(zones());
  CHECK(read.size() == 3);
  CHECK(infillZoneLines(read) == QStringList({kept("15_%: 52_% of the infill"), kept("38.3_%: 33_% of the infill"),
                                              kept("70_%: 15_% of the infill")}));
  // One without its share is left out.
  CHECK(infillZones(QJsonArray{QJsonObject{{QStringLiteral("density"), 15.0}}}).empty());
}

void noteTests() {
  const QStringList lines = infillTriedLines(optimised());
  CHECK(lines.size() == 4);
  CHECK(lines.at(1).contains(kept("(chosen): infill 21.4_%, stiffness 1.18, safety 2.10 material, 1.46 layers")));
  CHECK(!lines.at(0).contains(QStringLiteral("chosen")));
  CHECK(lines.at(2).endsWith(QStringLiteral(": heavier than the budget")));
  CHECK(lines.at(3).endsWith(QStringLiteral(": no interior left")));

  const QStringList compared = infillComparisonLines(optimised());
  CHECK(compared.size() == 4);
  CHECK(compared.at(0) == kept("18_% stiffer than uniform 20_% infill of the same mass"));
  CHECK(compared.at(1) == QStringLiteral("Material safety factor 2.10, uniform infill 2.00"));
  // The lower one says so.
  CHECK(compared.at(2) == QStringLiteral("Layer adhesion safety factor 1.46, lower than the uniform infill's 1.60"));
  CHECK(compared.at(3) == kept("Estimated mass 12.3_g, filament 4.1_m"));
  QJsonObject weaker = optimised();
  weaker.insert(QStringLiteral("stiffness_gain"), -0.054);
  CHECK(infillComparisonLines(weaker).at(0) == kept("5.4_% less stiff than uniform 20_% infill of the same mass"));

  CHECK(infillNote(QJsonObject()).isEmpty());
  QJsonObject stopped = optimised();
  stopped.insert(QStringLiteral("stopped"), true);
  CHECK(infillNote(stopped).split(QLatin1Char('\n')).size() == infillNote(optimised()).split(QLatin1Char('\n')).size() + 1);
}

void progressAndLogTests() {
  const QString progress =
      infillSolvingText(QStringLiteral("S"), QJsonObject{{QStringLiteral("wall_loops"), 3},
                                                         {QStringLiteral("done"), 1},
                                                         {QStringLiteral("counts"), 3},
                                                         {QStringLiteral("iteration"), 12}});
  CHECK(progress.startsWith(QStringLiteral("Solving S: infill with 3 wall loop")));
  CHECK(progress.endsWith(QStringLiteral("(2 of 3), iteration 12")));
  CHECK(infillLog(QStringLiteral("S"), optimised()) ==
        QStringLiteral("Simulation infill of S: 3 wall loops, zones 15 38.3 70 %, stiffness gain 0.180, tried 2 3 4 5, "
                       "lower safety layer"));
  CHECK(infillLog(QStringLiteral("S"), QJsonObject()).isEmpty());
}

void legendTests() {
  ResultsMesh mesh;
  // A triangle: the legend has the color scale of what is colored.
  mesh.points = {0.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f};
  mesh.values = {15.0f, 38.3f, 70.0f};
  mesh.triangles = {0, 1, 2};
  mesh.quantity = QStringLiteral("infill_zones");
  mesh.unit = QStringLiteral("%");
  mesh.min = 15.0;
  mesh.max = 70.0;
  mesh.zones = infillZones(zones());
  const LegendText text = legendText(mesh);
  CHECK(text.zones == infillZoneLines(mesh.zones));
  // The log line has ordinary spaces: the UI tests read it.
  CHECK(legendLog(text) == QStringLiteral("Simulation legend: infill_zones: 15 % to 70 %; Undeformed; zones 15 %: 52 % of "
                                          "the infill, 38.3 %: 33 % of the infill, 70 %: 15 % of the infill"));
  // Without zones the line is as it was.
  mesh.zones.clear();
  CHECK(legendLog(legendText(mesh)) == QStringLiteral("Simulation legend: infill_zones: 15 % to 70 %; Undeformed"));
}

} // namespace

int infillResultsTests() {
  failures = 0;
  zoneTests();
  noteTests();
  progressAndLogTests();
  legendTests();
  return failures;
}
MITCAD_UNIT_TEST(infillResultsTests);
