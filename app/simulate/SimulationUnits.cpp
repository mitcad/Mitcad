// SPDX-License-Identifier: MIT
#include "SimulationUnits.hpp"

#include <algorithm>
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

// A number of so many significant digits, never with an exponent and without
// zeros at its end. `beside`: a size it was reckoned from (a temperature
// scale's offset), whose digits it has no more of.
QString plainDigits(double value, int digits, int mostDecimals, double beside = 0.0) {
  const double size = std::max(std::abs(value), std::abs(beside));
  const int decimals =
      size > 0.0 ? std::clamp(digits - 1 - static_cast<int>(std::floor(std::log10(size))), 0, mostDecimals) : 0;
  QString text = QString::number(value, 'f', decimals);
  if (decimals > 0) {
    while (text.endsWith(QLatin1Char('0'))) {
      text.chop(1);
    }
    if (text.endsWith(QLatin1Char('.'))) {
      text.chop(1);
    }
  }
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

// A kept number keeps more digits than a field shows, so that a number typed
// in one unit is itself again after the other.
constexpr int kKeptDigits = 15;
constexpr int kFieldDigits = 12;
constexpr int kMostDecimals = 30;

bool isModelUnit(const QuantityUnit& unit) { return unit.size == 1.0 && unit.offset == 0.0; }

// What an expression typed in `unit` is kept between: "(" and ") * 25.4", or
// "((" and ") - 32) * 0.555…" with an offset.
QString keptBefore(const QuantityUnit& unit) {
  return unit.offset == 0.0 ? QStringLiteral("(") : QStringLiteral("((");
}
QString keptAfter(const QuantityUnit& unit) {
  const QString size = plainDigits(unit.size, kKeptDigits, kMostDecimals);
  return unit.offset == 0.0
             ? QStringLiteral(") * %1").arg(size)
             : QStringLiteral(") - %1) * %2").arg(plainDigits(unit.offset, kKeptDigits, kMostDecimals), size);
}

// Whether each parenthesis of an expression closes one opened before it.
bool closesItsOwn(const QString& expression) {
  int open = 0;
  for (const QChar character : expression) {
    if (character == QLatin1Char('(')) {
      ++open;
    } else if (character == QLatin1Char(')') && --open < 0) {
      return false;
    }
  }
  return open == 0;
}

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

QString threeDigits(double value) {
  if (!std::isfinite(value)) {
    return QString::number(value);
  }
  return plainDigits(value, 3, 12);
}

QString startText(const QString& model, const QuantityUnit& unit) {
  bool isNumber = false;
  const double value = model.toDouble(&isNumber);
  if (!isNumber || isModelUnit(unit)) {
    return model;
  }
  // Rounded first: threeDigits keeps every digit of a number from 1000 up.
  return threeDigits(QString::number(toShown(value, unit), 'g', 3).toDouble());
}

std::function<QString(const QString&, const QString&)> startsIn(QuantityUnit Units::* quantity) {
  return [quantity](const QString& model, const QString& lengthUnit) {
    return startText(model, unitsFor(lengthUnit).*quantity);
  };
}

QString keptText(const QString& text, const QuantityUnit& unit) {
  const QString typed = text.trimmed();
  if (typed.isEmpty() || isModelUnit(unit)) {
    return typed;
  }
  bool isNumber = false;
  const double value = typed.toDouble(&isNumber);
  if (isNumber && std::isfinite(value)) {
    return plainDigits(toModel(value, unit), kKeptDigits, kMostDecimals);
  }
  return keptBefore(unit) + typed + keptAfter(unit);
}

QString textFromKept(const QString& kept, const QuantityUnit& unit) {
  const QString model = kept.trimmed();
  if (model.isEmpty()) {
    return model;
  }
  bool isNumber = false;
  const double value = model.toDouble(&isNumber);
  if (isNumber && std::isfinite(value)) {
    return plainDigits(toShown(value, unit), kFieldDigits, kMostDecimals, unit.offset);
  }
  if (isModelUnit(unit)) {
    return model;
  }
  // An expression typed in this unit: as it was typed.
  const QString before = keptBefore(unit);
  const QString after = keptAfter(unit);
  if (model.size() > before.size() + after.size() && model.startsWith(before) && model.endsWith(after)) {
    const QString typed = model.mid(before.size(), model.size() - before.size() - after.size());
    if (closesItsOwn(typed)) {
      return typed;
    }
  }
  const QString shown =
      QStringLiteral("(%1) / %2").arg(model, plainDigits(unit.size, kKeptDigits, kMostDecimals));
  return unit.offset == 0.0
             ? shown
             : QStringLiteral("%1 + %2").arg(shown, plainDigits(unit.offset, kKeptDigits, kMostDecimals));
}

QString startInOtherUnit(const QString& text, const QString& made, const QString& builtIn,
                         const QuantityUnit& before, const QuantityUnit& now) {
  const QString typed = text.trimmed();
  if (typed.isEmpty()) {
    return text;
  }
  if (typed == textFromKept(made, before)) {
    return textFromKept(made, now);
  }
  return typed == startText(builtIn, before) ? startText(builtIn, now) : text;
}

QuantityUnit legendUnit(const QString& quantity, const Units& units) {
  if (quantity.startsWith(QLatin1String("displacement")) || quantity == QLatin1String("contact_gap") ||
      quantity == QLatin1String("contact_sliding")) {
    return units.length;
  }
  if (quantity == QLatin1String("von_mises") || quantity == QLatin1String("tresca") ||
      quantity == QLatin1String("contact_pressure") || quantity.endsWith(QLatin1String("_principal")) ||
      quantity.startsWith(QLatin1String("stress_"))) {
    return units.stress;
  }
  if (quantity == QLatin1String("temperature")) {
    return units.temperature;
  }
  if (quantity.startsWith(QLatin1String("heat_flux"))) {
    return units.heatFlux;
  }
  // A member's diagram.
  if (quantity == QLatin1String("axial_force") || quantity.startsWith(QLatin1String("shear_force"))) {
    return units.force;
  }
  if (quantity == QLatin1String("torque") || quantity.startsWith(QLatin1String("bending_moment"))) {
    return units.moment;
  }
  return {};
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
  // The value that stands for itself and everything over it (a fatigue
  // strength in MPa), 0 where there is none.
  if (mesh.orMore > 0.0) {
    mesh.orMore = toShown(mesh.orMore, *shown);
  }
  mesh.unit = shown->name;
}

} // namespace mitcad::simulate
