// SPDX-License-Identifier: MIT
// An optimized infill in words (mitcad#6068, simulate/InfillResults.hpp):
// the Results panel's note, a running solve's progress, the log line and the
// legend's zones, from answers as the model gives them.
#include "AskedTexts.hpp"
#include "UnitTests.hpp"
#include "simulate/InfillResults.hpp"
#include "simulate/SimulationResults.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QLocale>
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
  // Each line is one lookup of one sentence, the wall loops with their
  // plural forms (mitcad#6973).
  {
    AskedTexts asked;
    CHECK(infillTriedLines(optimised()) ==
          QStringList({kept("2 wall loop(s): infill 21.4_%, stiffness 1.10, safety 2.10 material, 1.46 layers"),
                       kept("3 wall loop(s) (chosen): infill 21.4_%, stiffness 1.18, safety 2.10 material, 1.46 layers"),
                       QStringLiteral("4 wall loop(s): heavier than the budget"),
                       QStringLiteral("5 wall loop(s): no interior left")}));
    CHECK(asked.take() ==
          QStringList(
              {QStringLiteral("%n wall loop(s): infill %1, stiffness %2, safety %3 material, %4 layers [2]"),
               QStringLiteral("%n wall loop(s) (chosen): infill %1, stiffness %2, safety %3 material, %4 layers [3]"),
               QStringLiteral("%n wall loop(s): heavier than the budget [4]"),
               QStringLiteral("%n wall loop(s): no interior left [5]")}));
    CHECK(infillNote(optimised()).startsWith(QStringLiteral("Optimized infill: 3 wall loop(s)\n")));
    CHECK(asked.take().value(0) == QStringLiteral("Optimized infill: %n wall loop(s) [3]"));
  }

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

// The wall loops tried, 3 of them chosen, without the factor `key`.
QJsonObject without(const QString& key) {
  QJsonObject results = optimised();
  QJsonArray counts;
  for (const bool chosen : {false, true}) {
    QJsonObject one = tried(chosen ? 3 : 2, QStringLiteral("solved"), chosen, 1.1);
    one.insert(key, QJsonValue(QJsonValue::Null));
    counts.append(one);
  }
  results.insert(QStringLiteral("tried"), counts);
  QJsonObject uniform = results.value(QStringLiteral("uniform")).toObject();
  uniform.remove(key);
  results.insert(QStringLiteral("uniform"), uniform);
  results.insert(QStringLiteral("lower_safety"), QJsonArray());
  return results;
}

// A factor the results do not have is a dash in its place, and no line looks
// up a word for it (mitcad#7143).
void missingFactorTests() {
  const QStringList triedTexts = {
      QStringLiteral("%n wall loop(s): infill %1, stiffness %2, safety %3 material, %4 layers [2]"),
      QStringLiteral("%n wall loop(s) (chosen): infill %1, stiffness %2, safety %3 material, %4 layers [3]")};
  const QStringList comparedTexts = {
      QStringLiteral("%1 stiffer than uniform %2 infill of the same mass"),
      QStringLiteral("Material safety factor %1, uniform infill %2"),
      QStringLiteral("Layer adhesion safety factor %1, uniform infill %2"),
      QStringLiteral("Estimated mass %1, filament %2")};
  AskedTexts asked;

  const QJsonObject stiffness = without(QStringLiteral("stiffness"));
  CHECK(infillTriedLines(stiffness) ==
        QStringList({kept("2 wall loop(s): infill 21.4_%, stiffness –, safety 2.10 material, 1.46 layers"),
                     kept("3 wall loop(s) (chosen): infill 21.4_%, stiffness –, safety 2.10 material, 1.46 layers")}));
  CHECK(asked.take() == triedTexts);

  const QJsonObject material = without(QStringLiteral("min_material_safety"));
  CHECK(infillTriedLines(material) ==
        QStringList({kept("2 wall loop(s): infill 21.4_%, stiffness 1.10, safety – material, 1.46 layers"),
                     kept("3 wall loop(s) (chosen): infill 21.4_%, stiffness 1.10, safety – material, 1.46 layers")}));
  CHECK(asked.take() == triedTexts);
  CHECK(infillComparisonLines(material).mid(1, 2) ==
        QStringList({kept("Material safety factor –, uniform infill –"),
                     kept("Layer adhesion safety factor 1.46, uniform infill 1.60")}));
  CHECK(asked.take() == comparedTexts);

  const QJsonObject layer = without(QStringLiteral("min_layer_safety"));
  CHECK(infillTriedLines(layer) ==
        QStringList({kept("2 wall loop(s): infill 21.4_%, stiffness 1.10, safety 2.10 material, – layers"),
                     kept("3 wall loop(s) (chosen): infill 21.4_%, stiffness 1.10, safety 2.10 material, – layers")}));
  CHECK(asked.take() == triedTexts);
  CHECK(infillComparisonLines(layer).mid(1, 2) ==
        QStringList({kept("Material safety factor 2.10, uniform infill 2.00"),
                     kept("Layer adhesion safety factor –, uniform infill –")}));
  CHECK(asked.take() == comparedTexts);

  // A lower one with nothing to compare it with.
  QJsonObject lower = without(QStringLiteral("min_layer_safety"));
  lower.insert(QStringLiteral("lower_safety"), QJsonArray{QStringLiteral("layer")});
  CHECK(infillComparisonLines(lower).at(2) ==
        kept("Layer adhesion safety factor –, lower than the uniform infill's –"));
  CHECK(asked.take().at(2) == QStringLiteral("Layer adhesion safety factor %1, lower than the uniform infill's %2"));
}

// The lightest print's lines (mitcad#6645) without any factor: a dash too.
void missingLightestFactorTests() {
  const auto one = [](int loops, const QString& outcome, bool chosen) {
    return QJsonObject{{QStringLiteral("wall_loops"), loops}, {QStringLiteral("outcome"), outcome},
                       {QStringLiteral("chosen"), chosen},    {QStringLiteral("mass"), 14.0},
                       {QStringLiteral("mean_density"), 21.44}};
  };
  const QJsonObject results{
      {QStringLiteral("wall_loops"), 3},
      {QStringLiteral("tried"), QJsonArray{one(2, QStringLiteral("too_weak"), false), one(3, QStringLiteral("solved"), true),
                                           one(4, QStringLiteral("solved"), false)}},
      {QStringLiteral("lightest"), QJsonObject{{QStringLiteral("less_than_own"), 0.12}}}};
  AskedTexts asked;
  CHECK(infillTriedLines(results) ==
        QStringList({kept("2 wall loop(s): does not hold even at the highest infill, 14.0_g, safety – material, – layers"),
                     kept("3 wall loop(s) (chosen): holds, 14.0_g, infill 21.4_%, safety – material, – layers"),
                     kept("4 wall loop(s): holds, 14.0_g, infill 21.4_%, safety – material, – layers")}));
  CHECK(asked.take() ==
        QStringList(
            {QStringLiteral("%n wall loop(s): does not hold even at the highest infill, %1, safety %2 material, "
                            "%3 layers [2]"),
             QStringLiteral("%n wall loop(s) (chosen): holds, %1, infill %2, safety %3 material, %4 layers [3]"),
             QStringLiteral("%n wall loop(s): holds, %1, infill %2, safety %3 material, %4 layers [4]")}));
  CHECK(infillComparisonLines(results) ==
        QStringList{kept("12.0_% less plastic than the study's own print settings, whose lowest safety factor is –")});
  CHECK(asked.take() ==
        QStringList{QStringLiteral(
            "%1 less plastic than the study's own print settings, whose lowest safety factor is %2")});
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
  // These expectations use a decimal point regardless of the host locale.
  const QLocale before;
  QLocale::setDefault(QLocale::c());
  zoneTests();
  noteTests();
  missingFactorTests();
  missingLightestFactorTests();
  progressAndLogTests();
  legendTests();
  QLocale::setDefault(before);
  return failures;
}
MITCAD_UNIT_TEST(infillResultsTests);
