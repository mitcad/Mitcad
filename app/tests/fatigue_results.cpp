// SPDX-License-Identifier: MIT
// A fatigue study's answers in words, tables and a chart (mitcad#6150,
// simulate/FatigueResults.hpp), and its field's logarithmic legend
// (simulate/SimulationResults.hpp), from answers as the model gives them.
#include "UnitTests.hpp"
#include "simulate/FatigueResults.hpp"
#include "simulate/SimulationResults.hpp"
#include "simulate/SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "fatigue_results.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;
using namespace mitcad::simulate;

bool nearly(double a, double b) { return std::abs(a - b) <= 1e-9 * std::max(1.0, std::abs(b)); }

// Digit groups and units as the app writes them: an underscore here for the
// no-break space.
QString grouped(const char* text) {
  return QString::fromUtf8(text).replace(QLatin1Char('_'), QChar(0x00A0));
}

QJsonObject curve() {
  return {{QStringLiteral("material"), QStringLiteral("Steel")},
          {QStringLiteral("estimated"), true},
          {QStringLiteral("specimen"), QJsonArray{QJsonArray{1e3, 400.0}, QJsonArray{1e6, 200.0}}},
          {QStringLiteral("part"), QJsonArray{QJsonArray{1e3, 400.0}, QJsonArray{1e6, 100.0}}},
          {QStringLiteral("specimen_limit"), 200.0},
          {QStringLiteral("part_limit"), 100.0},
          {QStringLiteral("factors"), QJsonObject{{QStringLiteral("finish"), 0.7229},
                                                  {QStringLiteral("size"), 1.0},
                                                  {QStringLiteral("loading"), 0.85},
                                                  {QStringLiteral("reliability"), 0.814},
                                                  {QStringLiteral("notch"), 1.5}}}};
}

QJsonArray events() {
  return {QJsonObject{{QStringLiteral("name"), QStringLiteral("Start")},
                      {QStringLiteral("cycles"), 1e5},
                      {QStringLiteral("damage"), 1.197},
                      {QStringLiteral("amplitude"), 150.0},
                      {QStringLiteral("mean"), 0.0},
                      {QStringLiteral("reversed"), 150.0},
                      {QStringLiteral("life"), 83520.0}},
          QJsonObject{{QStringLiteral("name"), QStringLiteral("Idle")},
                      {QStringLiteral("cycles"), 1e6},
                      {QStringLiteral("damage"), 0.0},
                      {QStringLiteral("amplitude"), 20.0},
                      {QStringLiteral("mean"), 10.0},
                      {QStringLiteral("reversed"), 20.5},
                      {QStringLiteral("life"), QJsonValue()}}};
}

QJsonObject body() {
  return {{QStringLiteral("name"), QStringLiteral("Arm")},
          {QStringLiteral("curve"), curve()},
          {QStringLiteral("life"), 83520.0},
          {QStringLiteral("repeats"), 0.8352},
          {QStringLiteral("damage"), 1.1973},
          {QStringLiteral("safety_factor"), 0.97},
          {QStringLiteral("largest_stress"), 150.0},
          {QStringLiteral("events"), events()}};
}

void wordTests() {
  CHECK(cyclesText(83520.0) == grouped("83_500"));
  CHECK(cyclesText(999.6) == grouped("1_000"));
  CHECK(cyclesText(1e9) == grouped("1_000_000_000"));
  CHECK(cyclesText(12.0) == QStringLiteral("12"));
  CHECK(cyclesText(0.25) == QStringLiteral("0.25"));
  // The number and its word stay on one line (mitcad#6603).
  CHECK(legendValue(83520.0, QStringLiteral("cycles")) == grouped("83_500_cycles"));
  CHECK(lifeText(83520.0) == grouped("83_500_cycles"));
  CHECK(lifeText(QJsonValue()) == QStringLiteral("without end"));
  CHECK(lifeText(0.5) == QStringLiteral("under one cycle"));
  CHECK(lifeText(3e9) == grouped("over 1_000_000_000_cycles"));
}

void tableTests() {
  const Units metric = unitsFor(QStringLiteral("mm"));
  const NoteTable factors = factorTable(curve(), metric);
  CHECK(factors.lines.size() == 7 && factors.columns.isEmpty());
  CHECK(factors.lines.front().cells == QStringList{grouped("200_MPa")});
  CHECK(factors.lines.at(1).cells == QStringList{QString::fromUtf8("× 0.723")});
  CHECK(factors.lines.at(5).cells == QStringList{QString::fromUtf8("÷ 1.5")});
  CHECK(factors.lines.back().cells == QStringList{grouped("100_MPa")});
  CHECK(factorTable(QJsonObject(), metric).isEmpty());

  const NoteTable numbers = fatigueNumbers(body(), metric);
  CHECK(numbers.lines.size() == 6);
  CHECK(numbers.lines.at(1).cells == QStringList{QStringLiteral("0.835 times")});
  CHECK(numbers.lines.at(3).cells == QStringList{QStringLiteral("0.97")});
  // The factor against yielding beside it, when the material gives a yield
  // strength: 207 MPa over 100 MPa.
  QJsonObject soft = body();
  soft.insert(QStringLiteral("yield_safety_factor"), 2.07);
  const NoteTable yielding = fatigueNumbers(soft, metric);
  CHECK(yielding.lines.size() == 7);
  CHECK(yielding.lines.at(4).name == QStringLiteral("Safety factor against yielding"));
  CHECK(yielding.lines.at(4).cells == QStringList{QStringLiteral("2.07")});
  // One that never cracks has no number of times, and the largest safety
  // factor told stands for those over it.
  QJsonObject endless = body();
  endless.insert(QStringLiteral("life"), QJsonValue());
  endless.insert(QStringLiteral("repeats"), QJsonValue());
  endless.insert(QStringLiteral("safety_factor"), 100.0);
  const NoteTable safe = fatigueNumbers(endless, metric);
  CHECK(safe.lines.size() == 5);
  CHECK(safe.lines.at(2).cells == QStringList{QStringLiteral("100 or more")});

  const NoteTable list = eventTable(body(), unitsFor(QStringLiteral("in")));
  CHECK(list.columns.size() == 5 && list.lines.size() == 2);
  CHECK(list.lines.front().name == QStringLiteral("Start"));
  CHECK(list.lines.front().cells.value(0) == grouped("100_000"));
  CHECK(list.lines.front().cells.value(1).endsWith(grouped("_psi")));
  CHECK(list.lines.back().cells.value(3) == QStringLiteral("without end"));
}

void chartTests() {
  const NoteChart chart = snChart(curve(), events(), unitsFor(QStringLiteral("mm")));
  CHECK(chart.logarithmic && chart.series.size() == 2);
  // Two points and the level at the endurance limit; the part's solid, last.
  CHECK(chart.series.front().points.size() == 3 && nearly(chart.series.front().points.back().y(), 200.0));
  CHECK(chart.series.back().points.size() == 3 && nearly(chart.series.back().points.back().y(), 100.0));
  // The events on it: at its life, and one that never cracks it at the end.
  const auto& marks = chart.series.back().marks;
  CHECK(marks.size() == 2);
  CHECK(marks.size() == 2 && nearly(marks.front().x(), 83520.0) && nearly(marks.front().y(), 150.0));
  CHECK(marks.size() == 2 && nearly(marks.back().x(), chart.series.back().points.back().x()));
  CHECK(chart.yTitle == QStringLiteral("Stress amplitude (MPa)"));
  CHECK(snChart(QJsonObject(), events(), unitsFor(QStringLiteral("mm"))).isEmpty());
}

void legendTests() {
  QJsonObject field{{QStringLiteral("solved"), true},
                    {QStringLiteral("study"), QStringLiteral("Fatigue1")},
                    {QStringLiteral("quantity"), QStringLiteral("life")},
                    {QStringLiteral("unit"), QStringLiteral("cycles")},
                    {QStringLiteral("scale_type"), QStringLiteral("logarithmic")},
                    {QStringLiteral("or_more"), 1e9},
                    {QStringLiteral("min"), 1e3},
                    {QStringLiteral("max"), 1e9},
                    {QStringLiteral("points"), QJsonArray{0, 0, 0, 1, 0, 0, 0, 1, 0}},
                    {QStringLiteral("values"), QJsonArray{1e3, 1e6, 1e9}},
                    {QStringLiteral("triangles"), QJsonArray{0, 1, 2}}};
  const ResultsMesh mesh = ResultsMesh::of(field);
  // A life of a million lies half way from a thousand to a milliard.
  CHECK(nearly(mesh.colorAt(1e6), 0.5) && nearly(mesh.colorAt(1e3), 0.0) && nearly(mesh.colorAt(1e9), 1.0));
  const LegendText text = legendText(mesh);
  CHECK(text.low == grouped("1_000_cycles"));
  CHECK(text.high == grouped("1_000_000_000_cycles or more"));
  // The log line has ordinary spaces.
  CHECK(legendLog(text).contains(QStringLiteral(": 1 000 cycles to 1 000 000 000 cycles or more")));
  // The same values on a linear scale.
  field.insert(QStringLiteral("scale_type"), QStringLiteral("linear"));
  field.insert(QStringLiteral("or_more"), QJsonValue());
  const ResultsMesh linear = ResultsMesh::of(field);
  CHECK(linear.colorAt(1e6) < 0.01);
  CHECK(legendText(linear).high == grouped("1_000_000_000_cycles"));
}

} // namespace

int fatigueResultsTests() {
  failures = 0;
  wordTests();
  tableTests();
  chartTests();
  legendTests();
  return failures;
}
MITCAD_UNIT_TEST(fatigueResultsTests);
