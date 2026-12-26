// SPDX-License-Identifier: MIT
// The Simulate workspace's units (mitcad#3283, simulate/SimulationUnits.hpp): a
// metric design's N, MPa, N·mm and mm/s², an inch design's lbf, psi,
// lbf·in and in/s² with their sizes in the model's units, the round trip
// of a value, and a results mesh's stresses and displacements shown in
// psi and inches.
#include "UnitTests.hpp"
#include "simulate/SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <QLocale>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "simulation_units.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool close(double a, double b) { return std::abs(a - b) <= 1e-9 * std::max(1.0, std::abs(b)); }

using mitcad::simulate::Units;
using mitcad::simulate::unitsFor;

void metricTests() {
  for (const char* unit : {"mm", "cm", "m", ""}) {
    const Units units = unitsFor(QString::fromLatin1(unit));
    CHECK(!units.imperial);
    CHECK(units.force.name == QStringLiteral("N") && units.force.size == 1.0);
    CHECK(units.stress.name == QStringLiteral("MPa") && units.stress.size == 1.0);
    CHECK(units.length.name == QStringLiteral("mm"));
    CHECK(units.moment.name == QStringLiteral("N·mm"));
    CHECK(units.acceleration.name == QStringLiteral("mm/s²"));
  }
}

void inchTests() {
  for (const char* unit : {"in", "ft", "mil", "yd"}) {
    const Units units = unitsFor(QString::fromLatin1(unit));
    CHECK(units.imperial);
    CHECK(units.force.name == QStringLiteral("lbf"));
    CHECK(units.stress.name == QStringLiteral("psi"));
    CHECK(units.length.name == QStringLiteral("in"));
    CHECK(units.moment.name == QStringLiteral("lbf·in"));
    CHECK(units.acceleration.name == QStringLiteral("in/s²"));
  }
  const Units units = unitsFor(QStringLiteral("in"));
  // 1 lbf = 4.4482216152605 N; 1 psi = 0.00689475729 MPa; 1000 psi is
  // 6.89475729 MPa; 1 lbf·in = 112.98482902 N·mm; 386.0886 in/s² is the
  // standard gravity.
  CHECK(close(mitcad::simulate::toModel(1.0, units.force), 4.4482216152605));
  CHECK(close(mitcad::simulate::toModel(1000.0, units.stress), 6.894757293168361));
  CHECK(close(mitcad::simulate::toModel(1.0, units.moment), 112.98482902761671));
  CHECK(close(mitcad::simulate::toShown(9806.65, units.acceleration), 386.08858267716535));
  CHECK(close(mitcad::simulate::toShown(mitcad::simulate::toModel(-123.4, units.stress), units.stress), -123.4));
}

void resultsTests() {
  mitcad::simulate::ResultsMesh mesh;
  mesh.points = {0, 0, 0, 1, 0, 0, 0, 1, 0};
  mesh.values = {0.0f, 6.894757f, 68.94757f};
  mesh.triangles = {0, 1, 2};
  mesh.min = 0.0;
  mesh.max = 68.94757293168361;
  mesh.unit = QStringLiteral("MPa");
  // A value inside the bodies is converted, a worst element's quality is not.
  mitcad::simulate::ResultsMarker inside;
  inside.kind = mitcad::simulate::ResultsMarker::Kind::HiddenHighest;
  inside.value = 689.4757293168361;
  mitcad::simulate::ResultsMarker worst;
  worst.kind = mitcad::simulate::ResultsMarker::Kind::Worst;
  worst.value = 0.5;
  mesh.markers = {inside, worst};
  mitcad::simulate::ResultsMesh metric = mesh;
  mitcad::simulate::showInUnits(metric, unitsFor(QStringLiteral("mm")));
  CHECK(metric.unit == QStringLiteral("MPa") && close(metric.max, mesh.max));
  mitcad::simulate::showInUnits(mesh, unitsFor(QStringLiteral("in")));
  CHECK(mesh.unit == QStringLiteral("psi"));
  CHECK(close(mesh.max, 10000.0));
  CHECK(close(mesh.markers[0].value, 100000.0) && close(mesh.markers[1].value, 0.5));
  CHECK(std::abs(mesh.values[1] - 1000.0f) < 0.01f);
  CHECK(mesh.points[3] == 1.0f); // drawn in the model's millimetres
  mitcad::simulate::ResultsMesh moved;
  moved.values = {25.4f};
  moved.min = 0.0;
  moved.max = 25.4;
  moved.unit = QStringLiteral("mm");
  mitcad::simulate::showInUnits(moved, unitsFor(QStringLiteral("in")));
  CHECK(moved.unit == QStringLiteral("in") && close(moved.max, 1.0) && std::abs(moved.values[0] - 1.0f) < 1e-6f);
}

// Elastic supports, point masses and liquids (mitcad#6151).
void conditionTests() {
  using mitcad::simulate::toModel;
  const Units metric = unitsFor(QStringLiteral("mm"));
  CHECK(metric.stiffness.name == QStringLiteral("N/mm") && metric.stiffness.size == 1.0);
  CHECK(metric.stiffnessPerArea.name == QStringLiteral("N/mm³") && metric.stiffnessPerArea.size == 1.0);
  CHECK(metric.mass.name == QStringLiteral("kg") && metric.mass.size == 1.0);
  CHECK(metric.inertia.name == QStringLiteral("kg·mm²") && metric.inertia.size == 1.0);
  CHECK(metric.density.name == QStringLiteral("g/cm³") && metric.density.size == 1.0);
  // 1 lbf/in = 0.17512684 N/mm; 1 lbf/in³ = 2.7144714e-4 N/mm³; 1 lb·in² =
  // 292.63965 kg·mm²; 1 lb/in³ = 27.679905 g/cm³.
  const Units inch = unitsFor(QStringLiteral("in"));
  CHECK(inch.stiffness.name == QStringLiteral("lbf/in"));
  CHECK(std::abs(toModel(1.0, inch.stiffness) - 0.17512684) < 1e-8);
  CHECK(inch.stiffnessPerArea.name == QStringLiteral("lbf/in³"));
  CHECK(std::abs(toModel(1.0, inch.stiffnessPerArea) - 2.7144714e-4) < 1e-10);
  CHECK(inch.mass.name == QStringLiteral("lb") && close(toModel(1.0, inch.mass), 0.45359237));
  CHECK(inch.inertia.name == QStringLiteral("lb·in²"));
  CHECK(std::abs(toModel(1.0, inch.inertia) - 292.63965) < 1e-4);
  CHECK(inch.density.name == QStringLiteral("lb/in³"));
  CHECK(std::abs(toModel(1.0, inch.density) - 27.679905) < 1e-5);
}

// Heat (mitcad#3332): a metric design keeps the model's °C, W/m², W/m³,
// W/(m²·K), W/(m·K) and W; an inch design shows °F, BTU/(h·ft²),
// BTU/(h·ft³), BTU/(h·ft²·°F), BTU/(h·ft·°F) and BTU/h.
void thermalTests() {
  using mitcad::simulate::toModel;
  using mitcad::simulate::toShown;
  const Units metric = unitsFor(QStringLiteral("mm"));
  CHECK(metric.temperature.name == QStringLiteral("°C"));
  CHECK(close(toShown(100.0, metric.temperature), 100.0));
  CHECK(metric.heatFlux.name == QStringLiteral("W/m²") && metric.heatFlux.size == 1.0);
  CHECK(metric.heatGeneration.name == QStringLiteral("W/m³"));
  CHECK(metric.convection.name == QStringLiteral("W/(m²·K)"));
  CHECK(metric.conductivity.name == QStringLiteral("W/(m·K)"));
  CHECK(metric.heat.name == QStringLiteral("W"));
  const Units inch = unitsFor(QStringLiteral("in"));
  CHECK(inch.temperature.name == QStringLiteral("°F"));
  // 100 °C is 212 °F, -40 °C is -40 °F, 68 °F is 20 °C.
  CHECK(close(toShown(100.0, inch.temperature), 212.0));
  CHECK(close(toShown(-40.0, inch.temperature), -40.0));
  CHECK(close(toModel(68.0, inch.temperature), 20.0));
  CHECK(close(toShown(toModel(-123.4, inch.temperature), inch.temperature), -123.4));
  // 1 BTU/(h·ft²) = 3.1545907… W/m²; 1 BTU/(h·ft³) = 10.349707… W/m³;
  // 1 BTU/(h·ft²·°F) = 5.6782633… W/(m²·K); 1 BTU/(h·ft·°F) = 1.7307347…
  // W/(m·K); 1 BTU/h = 0.29307107… W.
  CHECK(inch.heatFlux.name == QStringLiteral("BTU/(h·ft²)"));
  CHECK(std::abs(toModel(1.0, inch.heatFlux) - 3.1545907) < 1e-6);
  CHECK(inch.heatGeneration.name == QStringLiteral("BTU/(h·ft³)"));
  CHECK(std::abs(toModel(1.0, inch.heatGeneration) - 10.349707) < 1e-5);
  CHECK(inch.convection.name == QStringLiteral("BTU/(h·ft²·°F)"));
  CHECK(std::abs(toModel(1.0, inch.convection) - 5.6782633) < 1e-6);
  CHECK(inch.conductivity.name == QStringLiteral("BTU/(h·ft·°F)"));
  CHECK(std::abs(toModel(1.0, inch.conductivity) - 1.7307347) < 1e-6);
  CHECK(inch.heat.name == QStringLiteral("BTU/h"));
  CHECK(std::abs(toModel(1.0, inch.heat) - 0.29307107) < 1e-8);
  // A thermal study's results: temperatures in °F, heat flux in
  // BTU/(h·ft²); a metric design's stay as the query gives them.
  mitcad::simulate::ResultsMesh temperatures;
  temperatures.values = {20.0f, 100.0f};
  temperatures.min = 20.0;
  temperatures.max = 100.0;
  temperatures.unit = QStringLiteral("°C");
  mitcad::simulate::ResultsMesh kept = temperatures;
  mitcad::simulate::showInUnits(kept, metric);
  CHECK(kept.unit == QStringLiteral("°C") && close(kept.max, 100.0));
  mitcad::simulate::showInUnits(temperatures, inch);
  CHECK(temperatures.unit == QStringLiteral("°F"));
  CHECK(close(temperatures.min, 68.0) && close(temperatures.max, 212.0));
  CHECK(std::abs(temperatures.values[1] - 212.0f) < 1e-4f);
  mitcad::simulate::ResultsMesh flux;
  flux.values = {3.1545907f};
  flux.min = 0.0;
  flux.max = 31.545907;
  flux.unit = QStringLiteral("W/m²");
  mitcad::simulate::showInUnits(flux, inch);
  CHECK(flux.unit == QStringLiteral("BTU/(h·ft²)"));
  CHECK(std::abs(flux.max - 10.0) < 1e-5 && std::abs(flux.values[0] - 1.0f) < 1e-5f);
}

// A long length without the locale's thousands separators, a zero without a
// minus (mitcad#6074).
void numberTests() {
  using mitcad::simulate::localNumber;
  const QLocale before;
  QLocale::setDefault(QLocale(QLocale::English, QLocale::UnitedStates));
  CHECK(localNumber(1600.0, 0) == QStringLiteral("1600"));
  CHECK(localNumber(12345.67, 1) == QStringLiteral("12345.7"));
  CHECK(localNumber(-0.04, 1) == QStringLiteral("0.0"));
  QLocale::setDefault(before);
}

// A number and its unit stay on one line (mitcad#6595).
void withUnitTests() {
  using mitcad::simulate::withUnit;
  CHECK(withUnit(QStringLiteral("12.3"), QStringLiteral("g")) == QStringLiteral("12.3\u00a0g"));
  CHECK(withUnit(QStringLiteral("5"), QStringLiteral("°")) == QStringLiteral("5°"));
  CHECK(withUnit(QStringLiteral("0.71"), QString()) == QStringLiteral("0.71"));
  // A size a language writes its own way (mitcad#6612).
  using mitcad::simulate::keptTogether;
  CHECK(keptTogether(QStringLiteral("1 h 20 min")) == QStringLiteral("1\u00a0h\u00a020\u00a0min"));
  CHECK(keptTogether(QStringLiteral("%75")) == QStringLiteral("%75"));
}

} // namespace

int simulationUnitsTests() {
  failures = 0;
  metricTests();
  inchTests();
  resultsTests();
  conditionTests();
  thermalTests();
  numberTests();
  withUnitTests();
  return failures;
}
MITCAD_UNIT_TEST(simulationUnitsTests);
