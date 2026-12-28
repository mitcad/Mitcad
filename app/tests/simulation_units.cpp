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
  // A fatigue strength that stands for itself and more, 400 MPa, is 58015 psi
  // (1 psi is 6894.757 Pa): only the values at it say "or more"
  // (mitcad#6634).
  mitcad::simulate::ResultsMesh strength;
  strength.values = {100.0f, 400.0f};
  strength.min = 100.0;
  strength.max = 400.0;
  strength.orMore = 400.0;
  strength.unit = QStringLiteral("MPa");
  mitcad::simulate::showInUnits(strength, unitsFor(QStringLiteral("in")));
  CHECK(std::abs(strength.orMore - 58015.1) < 0.1);
  CHECK(!strength.valueText(strength.min).contains(QStringLiteral("or more")));
  CHECK(strength.valueText(strength.max).contains(QStringLiteral("or more")));
  // None stays none.
  CHECK(mesh.orMore == 0.0 && !mesh.valueText(mesh.max).contains(QStringLiteral("or more")));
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
  // Three digits without an exponent (mitcad#6634).
  using mitcad::simulate::threeDigits;
  CHECK(threeDigits(0.0) == QStringLiteral("0") && threeDigits(-1e-15) == QStringLiteral("0"));
  CHECK(threeDigits(2.6987) == QStringLiteral("2.7") && threeDigits(-52.2349) == QStringLiteral("-52.2"));
  CHECK(threeDigits(0.0000123) == QStringLiteral("0.0000123"));
  CHECK(threeDigits(99.96) == QStringLiteral("100") && threeDigits(1234.4) == QStringLiteral("1234"));
  CHECK(threeDigits(2.5e6) == QStringLiteral("2500000"));
  QLocale::setDefault(before);
}

// The start values of the thermal panels (mitcad#7321): a metric design's as
// they stand, an inch design's the same quantities, rounded.
void startTests() {
  using mitcad::simulate::startsIn;
  const auto temperature = startsIn(&Units::temperature);
  const auto convection = startsIn(&Units::convection);
  const auto flux = startsIn(&Units::heatFlux);
  const auto generation = startsIn(&Units::heatGeneration);
  const QString mm = QStringLiteral("mm");
  CHECK(temperature(QStringLiteral("20"), mm) == QStringLiteral("20"));
  CHECK(convection(QStringLiteral("25"), mm) == QStringLiteral("25"));
  CHECK(flux(QStringLiteral("1000"), mm) == QStringLiteral("1000"));
  CHECK(generation(QStringLiteral("100000"), mm) == QStringLiteral("100000"));
  const QString inch = QStringLiteral("in");
  CHECK(temperature(QStringLiteral("20"), inch) == QStringLiteral("68"));
  CHECK(temperature(QStringLiteral("100"), inch) == QStringLiteral("212"));
  CHECK(temperature(QStringLiteral("120"), inch) == QStringLiteral("248"));
  // 25 / 5.6782633 = 4.4028; 5 / 5.6782633 = 0.88055; 1000 / 3.1545907 =
  // 317.00; 100000 / 10.349707 = 9662.1.
  CHECK(convection(QStringLiteral("25"), inch) == QStringLiteral("4.4"));
  CHECK(convection(QStringLiteral("5"), inch) == QStringLiteral("0.881"));
  CHECK(flux(QStringLiteral("1000"), inch) == QStringLiteral("317"));
  CHECK(generation(QStringLiteral("100000"), inch) == QStringLiteral("9660"));
  // No number: an empty field and a parameter's name stay.
  CHECK(temperature(QString(), inch).isEmpty());
  CHECK(temperature(QStringLiteral("room"), inch) == QStringLiteral("room"));
}

// The start values of the mechanical panels (mitcad#7325).
void mechanicalStartTests() {
  using mitcad::simulate::QuantityUnit;
  using mitcad::simulate::startsIn;
  const struct {
    QuantityUnit Units::* quantity;
    const char* metric;
    const char* inch;
  } starts[] = {
      {&Units::stress, "1", "145"},                    // 145.038 psi
      {&Units::force, "-100", "-22.5"},                // -22.481 lbf
      {&Units::force, "100", "22.5"},                  //
      {&Units::force, "10000", "2250"},                // 2248.09 lbf
      {&Units::force, "0", "0"},                       //
      {&Units::moment, "1000", "8.85"},                // 8.8507 lbf·in
      {&Units::stiffness, "1000", "5710"},             // 5710.15 lbf/in
      {&Units::stiffnessPerArea, "1000", "3680000"},   // 3683958.5 lbf/in³
      {&Units::mass, "1", "2.2"},                      // 2.2046 lb
      {&Units::length, "10", "0.394"},                 // 0.3937 in a second
  };
  for (const auto& start : starts) {
    const QString metric = QString::fromLatin1(start.metric);
    CHECK(startsIn(start.quantity)(metric, QStringLiteral("mm")) == metric);
    CHECK(startsIn(start.quantity)(metric, QStringLiteral("in")) == QString::fromLatin1(start.inch));
  }
}

// A field's text as Make Default and Repeat keep it: the same quantity in a
// metric and in an inch design (mitcad#7325).
void keptTests() {
  using mitcad::simulate::keptText;
  using mitcad::simulate::textFromKept;
  const Units metric = unitsFor(QStringLiteral("mm"));
  const Units inch = unitsFor(QStringLiteral("in"));
  // Made in a metric design: as typed there, converted in an inch one.
  const QString warm = keptText(QStringLiteral("22"), metric.temperature);
  CHECK(warm == QStringLiteral("22"));
  CHECK(textFromKept(warm, metric.temperature) == QStringLiteral("22"));
  CHECK(textFromKept(warm, inch.temperature) == QStringLiteral("71.6"));
  CHECK(textFromKept(QStringLiteral("2"), inch.stress) == QStringLiteral("290.07547546"));
  CHECK(textFromKept(QStringLiteral("-100"), inch.force) == QStringLiteral("-22.48089431"));
  // Made in an inch design: itself again there.
  CHECK(keptText(QStringLiteral("68"), inch.temperature) == QStringLiteral("20"));
  CHECK(keptText(QStringLiteral("-50"), inch.force) == QStringLiteral("-222.411080763025"));
  CHECK(textFromKept(QStringLiteral("-222.411080763025"), metric.force) == QStringLiteral("-222.411080763"));
  for (const char* number : {"1", "0.1", "14.5038", "-50", "100000", "0.000123", "0"}) {
    const QString typed = QString::fromLatin1(number);
    for (const auto quantity : {&Units::force, &Units::stress, &Units::moment, &Units::temperature,
                                &Units::convection, &Units::stiffnessPerArea, &Units::mass}) {
      CHECK(textFromKept(keptText(typed, inch.*quantity), inch.*quantity) == typed);
    }
  }
  // An expression in the design's parameters.
  const QString load = QStringLiteral("load * 2");
  CHECK(keptText(load, metric.force) == load);
  CHECK(keptText(load, inch.force) == QStringLiteral("(load * 2) * 4.4482216152605"));
  CHECK(textFromKept(keptText(load, inch.force), inch.force) == load);
  CHECK(textFromKept(keptText(load, inch.force), metric.force) == QStringLiteral("(load * 2) * 4.4482216152605"));
  CHECK(textFromKept(load, inch.force) == QStringLiteral("(load * 2) / 4.4482216152605"));
  const QString room = QStringLiteral("room");
  CHECK(keptText(room, inch.temperature) == QStringLiteral("((room) - 32) * 0.555555555555556"));
  CHECK(textFromKept(keptText(room, inch.temperature), inch.temperature) == room);
  CHECK(textFromKept(room, inch.temperature) == QStringLiteral("(room) / 0.555555555555556 + 32"));
  // Two expressions that only look like one kept.
  CHECK(textFromKept(QStringLiteral("(a) + (b) * 4.4482216152605"), inch.force) ==
        QStringLiteral("((a) + (b) * 4.4482216152605) / 4.4482216152605"));
  // An empty field stays empty.
  CHECK(keptText(QString(), inch.force).isEmpty() && textFromKept(QString(), inch.temperature).isEmpty());
}

// A field still at its start follows a unit another input changes.
void otherUnitTests() {
  using mitcad::simulate::legendUnit;
  using mitcad::simulate::startInOtherUnit;
  const Units metric = unitsFor(QStringLiteral("mm"));
  const Units inch = unitsFor(QStringLiteral("in"));
  const QString builtIn = QStringLiteral("1000");
  const QString made = QStringLiteral("500");
  const auto change = [&](const char* text, const QString& kept, const Units& units, bool perArea) {
    return startInOtherUnit(QString::fromLatin1(text), kept, builtIn,
                            perArea ? units.stiffness : units.stiffnessPerArea,
                            perArea ? units.stiffnessPerArea : units.stiffness);
  };
  CHECK(change("5710", QString(), inch, true) == QStringLiteral("3680000"));
  CHECK(change("3680000", QString(), inch, false) == QStringLiteral("5710"));
  CHECK(change("2855.07357737", made, inch, true) == QStringLiteral("1841979.26917"));
  CHECK(change("1841979.26917", made, inch, false) == QStringLiteral("2855.07357737"));
  // Typed by the user: as it stands, and a metric design's always.
  CHECK(change("600", made, inch, true) == QStringLiteral("600"));
  CHECK(change("", made, inch, true).isEmpty());
  CHECK(change("1000", QString(), metric, true) == builtIn);
  CHECK(change("500", made, metric, true) == made);

  CHECK(legendUnit(QStringLiteral("von_mises"), inch).name == QStringLiteral("psi"));
  CHECK(legendUnit(QStringLiteral("max_principal"), metric).name == QStringLiteral("MPa"));
  CHECK(legendUnit(QStringLiteral("stress_xy"), inch).name == QStringLiteral("psi"));
  CHECK(legendUnit(QStringLiteral("displacement_x"), inch).name == QStringLiteral("in"));
  CHECK(legendUnit(QStringLiteral("contact_gap"), inch).name == QStringLiteral("in"));
  CHECK(legendUnit(QStringLiteral("contact_pressure"), inch).name == QStringLiteral("psi"));
  CHECK(legendUnit(QStringLiteral("temperature"), inch).name == QStringLiteral("°F"));
  CHECK(legendUnit(QStringLiteral("heat_flux_z"), inch).name == QStringLiteral("BTU/(h·ft²)"));
  CHECK(legendUnit(QStringLiteral("shear_force_1"), inch).name == QStringLiteral("lbf"));
  CHECK(legendUnit(QStringLiteral("bending_moment_2"), inch).name == QStringLiteral("lbf·in"));
  for (const char* plain : {"safety_factor", "equivalent_strain", "contact_status", "infill_density"}) {
    const mitcad::simulate::QuantityUnit unit = legendUnit(QString::fromLatin1(plain), inch);
    CHECK(unit.name.isEmpty() && unit.size == 1.0 && unit.offset == 0.0);
  }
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
  startTests();
  mechanicalStartTests();
  keptTests();
  otherUnitTests();
  withUnitTests();
  return failures;
}
MITCAD_UNIT_TEST(simulationUnitsTests);
