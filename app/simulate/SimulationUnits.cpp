// SPDX-License-Identifier: MIT
#include "SimulationUnits.hpp"

#include <cmath>

#include <QLocale>

namespace mitcad::simulate {

namespace {

// Exact by definition: the inch 25.4 mm, the pound-force 0.45359237 kg
// times the standard gravity 9.80665 m/s².
constexpr double kInch = 25.4;
constexpr double kPoundForce = 4.4482216152605;
// The International Table British thermal unit, 1055.05585262 J, per hour
// in watts; the foot in metres; a degree Fahrenheit is 5/9 of a kelvin.
constexpr double kBtuPerHour = 1055.05585262 / 3600.0;
constexpr double kFoot = 0.3048;
constexpr double kFahrenheit = 5.0 / 9.0;
constexpr double kPound = 0.45359237; // kg, exact

} // namespace

Units unitsFor(const QString& lengthUnit) {
  const QString unit = lengthUnit.trimmed().toLower();
  Units units;
  units.imperial = unit == QStringLiteral("in") || unit == QStringLiteral("inch") || unit == QStringLiteral("ft") ||
                   unit == QStringLiteral("mil") || unit == QStringLiteral("yd");
  if (units.imperial) {
    units.length = {QStringLiteral("in"), kInch};
    units.force = {QStringLiteral("lbf"), kPoundForce};
    units.stress = {QStringLiteral("psi"), kPoundForce / (kInch * kInch)};
    units.moment = {QStringLiteral("lbf·in"), kPoundForce * kInch};
    units.acceleration = {QStringLiteral("in/s²"), kInch};
    units.temperature = {QStringLiteral("°F"), kFahrenheit, 32.0};
    units.heatFlux = {QStringLiteral("BTU/(h·ft²)"), kBtuPerHour / (kFoot * kFoot)};
    units.heatGeneration = {QStringLiteral("BTU/(h·ft³)"), kBtuPerHour / (kFoot * kFoot * kFoot)};
    units.convection = {QStringLiteral("BTU/(h·ft²·°F)"), kBtuPerHour / (kFoot * kFoot * kFahrenheit)};
    units.conductivity = {QStringLiteral("BTU/(h·ft·°F)"), kBtuPerHour / (kFoot * kFahrenheit)};
    units.heat = {QStringLiteral("BTU/h"), kBtuPerHour};
    units.stiffness = {QStringLiteral("lbf/in"), kPoundForce / kInch};
    units.stiffnessPerArea = {QStringLiteral("lbf/in³"), kPoundForce / (kInch * kInch * kInch)};
    units.mass = {QStringLiteral("lb"), kPound};
    units.inertia = {QStringLiteral("lb·in²"), kPound * kInch * kInch};
    // g/cm³ is kg per 1e6 mm³.
    units.density = {QStringLiteral("lb/in³"), kPound * 1e6 / (kInch * kInch * kInch)};
  } else {
    units.length = {QStringLiteral("mm"), 1.0};
    units.force = {QStringLiteral("N"), 1.0};
    units.stress = {QStringLiteral("MPa"), 1.0};
    units.moment = {QStringLiteral("N·mm"), 1.0};
    units.acceleration = {QStringLiteral("mm/s²"), 1.0};
    units.temperature = {QStringLiteral("°C"), 1.0};
    units.heatFlux = {QStringLiteral("W/m²"), 1.0};
    units.heatGeneration = {QStringLiteral("W/m³"), 1.0};
    units.convection = {QStringLiteral("W/(m²·K)"), 1.0};
    units.conductivity = {QStringLiteral("W/(m·K)"), 1.0};
    units.heat = {QStringLiteral("W"), 1.0};
    units.stiffness = {QStringLiteral("N/mm"), 1.0};
    units.stiffnessPerArea = {QStringLiteral("N/mm³"), 1.0};
    units.mass = {QStringLiteral("kg"), 1.0};
    units.inertia = {QStringLiteral("kg·mm²"), 1.0};
    units.density = {QStringLiteral("g/cm³"), 1.0};
  }
  return units;
}

QString localNumber(double value, int decimals) {
  const double step = std::pow(10.0, decimals);
  const double rounded = std::round(value * step) / step;
  QLocale locale;
  locale.setNumberOptions(locale.numberOptions() | QLocale::OmitGroupSeparator);
  return locale.toString(rounded == 0.0 ? 0.0 : rounded, 'f', decimals);
}

QString withUnit(const QString& number, const QString& unit) {
  if (unit.isEmpty()) {
    return number;
  }
  return unit == QStringLiteral("°") ? number + unit : number + QChar(0x00A0) + unit;
}

QString keptTogether(QString size) { return size.replace(QLatin1Char(' '), QChar(0x00A0)); }

void showInUnits(ResultsMesh& mesh, const Units& units) {
  const QuantityUnit* shown = nullptr;
  if (mesh.unit == QStringLiteral("mm")) {
    shown = &units.length;
  } else if (mesh.unit == QStringLiteral("MPa")) {
    shown = &units.stress;
  } else if (mesh.unit == QStringLiteral("°C")) {
    shown = &units.temperature;
  } else if (mesh.unit == QStringLiteral("W/m²")) {
    shown = &units.heatFlux;
  } else if (mesh.unit == QStringLiteral("N")) {
    // A member's diagram (mitcad#4809): its forces and moments.
    shown = &units.force;
  } else if (mesh.unit == QStringLiteral("N·mm")) {
    shown = &units.moment;
  }
  if (shown == nullptr || (shown->size == 1.0 && shown->offset == 0.0)) {
    return;
  }
  for (float& value : mesh.values) {
    value = static_cast<float>(toShown(value, *shown));
  }
  // The probes' values (mitcad#3881) and the iso-surfaces' (mitcad#5178).
  for (ResultsProbe& probe : mesh.probes) {
    probe.value = toShown(probe.value, *shown);
  }
  for (ResultsIso& iso : mesh.isoSurfaces) {
    iso.value = toShown(iso.value, *shown);
  }
  for (ResultsMarker& marker : mesh.markers) {
    if (marker.kind == ResultsMarker::Kind::HiddenLowest || marker.kind == ResultsMarker::Kind::HiddenHighest) {
      marker.value = toShown(marker.value, *shown);
    }
  }
  mesh.min = toShown(mesh.min, *shown);
  mesh.max = toShown(mesh.max, *shown);
  mesh.unit = shown->name;
}

} // namespace mitcad::simulate
