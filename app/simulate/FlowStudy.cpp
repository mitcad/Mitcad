// SPDX-License-Identifier: MIT
// The flow studies' shared logic: see FlowStudy.hpp.
#include "FlowStudy.hpp"
#include "../framework/LengthUnits.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <utility>

#include <QCoreApplication>

namespace mitcad::simulate {

namespace {

constexpr double kNone = std::numeric_limits<double>::quiet_NaN();

// The numbers', curves' and settings' names by the model's keys.
struct NamedKey {
  const char* key;
  const char* name;
};
const NamedKey kNames[] = {
    // Propeller.
    {"thrust", QT_TRANSLATE_NOOP("FlowStudy", "Thrust")},
    {"torque", QT_TRANSLATE_NOOP("FlowStudy", "Torque")},
    {"power", QT_TRANSLATE_NOOP("FlowStudy", "Shaft power")},
    {"efficiency", QT_TRANSLATE_NOOP("FlowStudy", "Efficiency")},
    {"figure_of_merit", QT_TRANSLATE_NOOP("FlowStudy", "Figure of merit")},
    {"ct", QT_TRANSLATE_NOOP("FlowStudy", "Thrust coefficient")},
    {"cp", QT_TRANSLATE_NOOP("FlowStudy", "Power coefficient")},
    {"advance_ratio", QT_TRANSLATE_NOOP("FlowStudy", "Advance ratio")},
    {"tip_mach", QT_TRANSLATE_NOOP("FlowStudy", "Tip Mach number")},
    {"reynolds", QT_TRANSLATE_NOOP("FlowStudy", "Reynolds number")},
    {"stalled", QT_TRANSLATE_NOOP("FlowStudy", "Stalled share")},
    {"end_speed", QT_TRANSLATE_NOOP("FlowStudy", "Speed without thrust")},
    {"diameter", QT_TRANSLATE_NOOP("FlowStudy", "Diameter")},
    {"flight_speed", QT_TRANSLATE_NOOP("FlowStudy", "Flight speed")},
    {"rotation_speed", QT_TRANSLATE_NOOP("FlowStudy", "Rotation speed")},
    {"blade_start", QT_TRANSLATE_NOOP("FlowStudy", "Blade start")},
    {"reverse", QT_TRANSLATE_NOOP("FlowStudy", "Reversed rotation")},
    {"height", QT_TRANSLATE_NOOP("FlowStudy", "Height above the sea")},
    {"temperature", QT_TRANSLATE_NOOP("FlowStudy", "Temperature")},
    {"axis.origin", QT_TRANSLATE_NOOP("FlowStudy", "Axis position")},
    {"axis.direction", QT_TRANSLATE_NOOP("FlowStudy", "Axis direction")},
    {"bodies", QT_TRANSLATE_NOOP("FlowStudy", "Bodies")},
    // Wind turbine (mitcad#8139).
    {"power_coefficient", QT_TRANSLATE_NOOP("FlowStudy", "Power coefficient")},
    {"thrust_coefficient", QT_TRANSLATE_NOOP("FlowStudy", "Thrust coefficient")},
    {"tip_speed_ratio", QT_TRANSLATE_NOOP("FlowStudy", "Tip speed ratio")},
    {"starting_torque", QT_TRANSLATE_NOOP("FlowStudy", "Starting torque")},
    {"best_rotation_speed", QT_TRANSLATE_NOOP("FlowStudy", "Best rotation speed")},
    {"best_power", QT_TRANSLATE_NOOP("FlowStudy", "Shaft power there")},
    {"best_power_coefficient", QT_TRANSLATE_NOOP("FlowStudy", "Power coefficient there")},
    {"runaway_speed", QT_TRANSLATE_NOOP("FlowStudy", "Rotation speed without a load")},
    {"power_at_best_speed", QT_TRANSLATE_NOOP("FlowStudy", "Shaft power at the best speed")},
    {"wind_speed", QT_TRANSLATE_NOOP("FlowStudy", "Wind speed")},
    {"wind_from_other_side", QT_TRANSLATE_NOOP("FlowStudy", "Wind from the other side")},
    // Fan (mitcad#8138).
    {"pressure", QT_TRANSLATE_NOOP("FlowStudy", "Pressure")},
    {"free_flow", QT_TRANSLATE_NOOP("FlowStudy", "Flow without pressure")},
    {"highest_pressure", QT_TRANSLATE_NOOP("FlowStudy", "Highest pressure")},
    {"standing_thrust", QT_TRANSLATE_NOOP("FlowStudy", "Standing thrust")},
    {"standing_power", QT_TRANSLATE_NOOP("FlowStudy", "Shaft power standing")},
    {"gap", QT_TRANSLATE_NOOP("FlowStudy", "Gap")},
    // Pump.
    {"flow", QT_TRANSLATE_NOOP("FlowStudy", "Best flow")},
    {"flow_low", QT_TRANSLATE_NOOP("FlowStudy", "Best flow, lowest")},
    {"flow_high", QT_TRANSLATE_NOOP("FlowStudy", "Best flow, highest")},
    {"head", QT_TRANSLATE_NOOP("FlowStudy", "Head")},
    {"pressure_rise", QT_TRANSLATE_NOOP("FlowStudy", "Pressure rise")},
    {"shaft_power", QT_TRANSLATE_NOOP("FlowStudy", "Shaft power")},
    {"npsh_low", QT_TRANSLATE_NOOP("FlowStudy", "NPSH, lowest")},
    {"npsh_high", QT_TRANSLATE_NOOP("FlowStudy", "NPSH, highest")},
    // Two numbers that are the ends of a range, on one line.
    {"npsh_range", QT_TRANSLATE_NOOP("FlowStudy", "NPSH")},
    {"flow_range", QT_TRANSLATE_NOOP("FlowStudy", "Best flow, range")},
    {"specific_speed", QT_TRANSLATE_NOOP("FlowStudy", "Specific speed")},
    {"throat_area", QT_TRANSLATE_NOOP("FlowStudy", "Throat area")},
    {"outlet_diameter", QT_TRANSLATE_NOOP("FlowStudy", "Outlet diameter")},
    {"ring_gap", QT_TRANSLATE_NOOP("FlowStudy", "Ring gap")},
    {"roughness", QT_TRANSLATE_NOOP("FlowStudy", "Roughness")},
    {"liquid.type", QT_TRANSLATE_NOOP("FlowStudy", "Liquid")},
    {"liquid.temperature", QT_TRANSLATE_NOOP("FlowStudy", "Liquid's temperature")},
    {"liquid.density", QT_TRANSLATE_NOOP("FlowStudy", "Liquid's density")},
    {"liquid.viscosity", QT_TRANSLATE_NOOP("FlowStudy", "Liquid's viscosity")},
    // External flow.
    {"drag", QT_TRANSLATE_NOOP("FlowStudy", "Drag")},
    {"lift", QT_TRANSLATE_NOOP("FlowStudy", "Lift")},
    {"side", QT_TRANSLATE_NOOP("FlowStudy", "Side force")},
    {"largest_across", QT_TRANSLATE_NOOP("FlowStudy", "Largest force across the flow")},
    {"drag_coefficient", QT_TRANSLATE_NOOP("FlowStudy", "Drag coefficient")},
    {"lift_coefficient", QT_TRANSLATE_NOOP("FlowStudy", "Lift coefficient")},
    {"side_coefficient", QT_TRANSLATE_NOOP("FlowStudy", "Side force coefficient")},
    {"moment_coefficient", QT_TRANSLATE_NOOP("FlowStudy", "Moment coefficient")},
    {"frontal_area", QT_TRANSLATE_NOOP("FlowStudy", "Frontal area")},
    {"shedding_frequency", QT_TRANSLATE_NOOP("FlowStudy", "Vortex shedding")},
    {"cell_size", QT_TRANSLATE_NOOP("FlowStudy", "Cell size")},
    {"time", QT_TRANSLATE_NOOP("FlowStudy", "Time")},
    {"direction", QT_TRANSLATE_NOOP("FlowStudy", "Flow direction")},
    {"detail", QT_TRANSLATE_NOOP("FlowStudy", "Detail")},
    {"ground", QT_TRANSLATE_NOOP("FlowStudy", "Gap to the ground")},
    {"fluid", QT_TRANSLATE_NOOP("FlowStudy", "Fluid")},
    {"fluid.density", QT_TRANSLATE_NOOP("FlowStudy", "Fluid's density")},
    {"fluid.viscosity", QT_TRANSLATE_NOOP("FlowStudy", "Fluid's viscosity")},
    // Aerodynamics.
    {"stall_speed", QT_TRANSLATE_NOOP("FlowStudy", "Stall speed")},
    {"stall_angle", QT_TRANSLATE_NOOP("FlowStudy", "Stall angle")},
    {"highest_lift", QT_TRANSLATE_NOOP("FlowStudy", "Highest lift coefficient")},
    {"best_lift_to_drag", QT_TRANSLATE_NOOP("FlowStudy", "Best lift-to-drag ratio")},
    {"best_glide_speed", QT_TRANSLATE_NOOP("FlowStudy", "Best glide speed")},
    {"speed", QT_TRANSLATE_NOOP("FlowStudy", "Speed")},
    {"lift_to_drag", QT_TRANSLATE_NOOP("FlowStudy", "Lift-to-drag ratio")},
    {"sink_rate", QT_TRANSLATE_NOOP("FlowStudy", "Sink rate")},
    {"angle_of_attack", QT_TRANSLATE_NOOP("FlowStudy", "Angle of attack")},
    {"elevator", QT_TRANSLATE_NOOP("FlowStudy", "Elevator")},
    {"stability_margin", QT_TRANSLATE_NOOP("FlowStudy", "Stability margin")},
    {"ahead_of_neutral_point", QT_TRANSLATE_NOOP("FlowStudy", "Ahead of the neutral point")},
    {"neutral_point_spread", QT_TRANSLATE_NOOP("FlowStudy", "Neutral point's spread")},
    {"mass", QT_TRANSLATE_NOOP("FlowStudy", "Mass")},
    {"center_of_gravity", QT_TRANSLATE_NOOP("FlowStudy", "Center of gravity")},
    {"area", QT_TRANSLATE_NOOP("FlowStudy", "Wing area")},
    {"span", QT_TRANSLATE_NOOP("FlowStudy", "Wing span")},
    {"rough_surface", QT_TRANSLATE_NOOP("FlowStudy", "Rough surface")},
    {"extra_drag_area", QT_TRANSLATE_NOOP("FlowStudy", "Extra drag area")},
    {"target_margin", QT_TRANSLATE_NOOP("FlowStudy", "Wanted stability margin")},
    // Loudspeaker (mitcad#7998).
    {"lower_limit", QT_TRANSLATE_NOOP("FlowStudy", "3 dB down at")},
    {"tuning", QT_TRANSLATE_NOOP("FlowStudy", "Tuning")},
    {"volume", QT_TRANSLATE_NOOP("FlowStudy", "Volume")},
    {"lowest_impedance", QT_TRANSLATE_NOOP("FlowStudy", "Lowest impedance")},
    {"largest_excursion", QT_TRANSLATE_NOOP("FlowStudy", "Largest excursion")},
    {"port_speed", QT_TRANSLATE_NOOP("FlowStudy", "Air speed in the port")},
    {"panel_frequency", QT_TRANSLATE_NOOP("FlowStudy", "A panel moves the most at")},
    {"panel_speed", QT_TRANSLATE_NOOP("FlowStudy", "Its speed")},
    {"walls_sound", QT_TRANSLATE_NOOP("FlowStudy", "Walls beside the drivers")},
    {"level", QT_TRANSLATE_NOOP("FlowStudy", "Level")},
    {"impedance", QT_TRANSLATE_NOOP("FlowStudy", "Impedance")},
    {"excursion", QT_TRANSLATE_NOOP("FlowStudy", "Excursion")},
    {"level_with_walls", QT_TRANSLATE_NOOP("FlowStudy", "Level with air and walls")},
    {"level_around", QT_TRANSLATE_NOOP("FlowStudy", "Level by the radiation")},
    {"directivity_index", QT_TRANSLATE_NOOP("FlowStudy", "Directivity index")},
    {"frequency", QT_TRANSLATE_NOOP("FlowStudy", "Frequency")},
    {"voltage", QT_TRANSLATE_NOOP("FlowStudy", "Voltage")},
    {"distance", QT_TRANSLATE_NOOP("FlowStudy", "Distance")},
    {"in_wall", QT_TRANSLATE_NOOP("FlowStudy", "In a large wall")},
    {"surroundings", QT_TRANSLATE_NOOP("FlowStudy", "Surroundings")},
    {"losses.absorption", QT_TRANSLATE_NOOP("FlowStudy", "Q by absorption")},
    {"losses.leak", QT_TRANSLATE_NOOP("FlowStudy", "Q by leaks")},
    {"losses.port", QT_TRANSLATE_NOOP("FlowStudy", "Q by the port")}};

// What a static study compares (mitcad#8144), each under its load case's or
// its Aircraft Load's name: "Load Case 1.max_displacement", "Aircraft1.angle".
const NamedKey kStaticNames[] = {
    {"max_displacement", QT_TRANSLATE_NOOP("FlowStudy", "Largest displacement")},
    {"max_von_mises", QT_TRANSLATE_NOOP("FlowStudy", "Largest von Mises stress")},
    {"min_safety_factor", QT_TRANSLATE_NOOP("FlowStudy", "Lowest safety factor")},
    {"lift", QT_TRANSLATE_NOOP("FlowStudy", "Lift")},
    {"drag", QT_TRANSLATE_NOOP("FlowStudy", "Drag")},
    {"lift_coefficient", QT_TRANSLATE_NOOP("FlowStudy", "Lift coefficient")},
    {"drag_coefficient", QT_TRANSLATE_NOOP("FlowStudy", "Drag coefficient")},
    {"load_factor", QT_TRANSLATE_NOOP("FlowStudy", "Load factor")},
    {"angle", QT_TRANSLATE_NOOP("FlowStudy", "Angle of attack")},
    {"speed", QT_TRANSLATE_NOOP("FlowStudy", "Speed")}};

// Such a name in words, "Aircraft1: Angle of attack"; empty for any other one.
QString staticName(const QString& name) {
  const qsizetype dot = name.lastIndexOf(QLatin1Char('.'));
  // A setting of a load ("loads.Rotation1.speed") is no number of one.
  if (dot <= 0 || name.startsWith(QLatin1String("loads."))) {
    return QString();
  }
  for (const NamedKey& known : kStaticNames) {
    if (name.mid(dot + 1) == QLatin1String(known.key)) {
      return QStringLiteral("%1: %2").arg(name.left(dot), QCoreApplication::translate("FlowStudy", known.name));
    }
  }
  return QString();
}

// A parameter's name as a table and a chart have it: the design's own, or an
// Aircraft Load's value in words.
QString parameterName(const QString& name, const QString& kind) {
  const QString words = kind == QLatin1String("static") ? staticName(name) : QString();
  return words.isEmpty() ? name : words;
}

// A parameter's value as its text shows it: the number and its unit. The
// model's lengths are in mm and its angles in radians; an Aircraft Load's
// angle is in degrees ("5°") and its speed in m/s, shown in the design's unit.
struct ShownParameter {
  double value = kNone;
  QString unit;
  QString text;
};
ShownParameter shownParameter(double value, const QString& text, const Units& units) {
  if (text.endsWith(QChar(0x00B0))) {
    return {value, QStringLiteral("°"), text};
  }
  if (text.endsWith(QLatin1String(" m/s"))) {
    const QuantityUnit speed = flowUnit(QStringLiteral("m/s"), units);
    const double shown = toShown(value, speed);
    return {shown, speed.name, units.imperial ? withUnit(QString::number(shown, 'g', 4), speed.name) : text};
  }
  const QString unit = text.section(QLatin1Char(' '), 1);
  switch (parameterKind(unit)) {
  case ParameterKind::Length: {
    // A unit lengthUnitSize does not know (km) is said in mm.
    const double size = lengthUnitSize(unit);
    return {value / size, size == 1.0 ? QStringLiteral("mm") : unit, text};
  }
  case ParameterKind::Angle:
    return {value * 180.0 / 3.14159265358979323846, QStringLiteral("°"), text};
  case ParameterKind::Number:
  case ParameterKind::None:
    break;
  }
  return {value, unit, text};
}

// A share from 0 to 1, shown in percent.
bool isShare(const QString& name, const QString& unit) {
  return unit.isEmpty() && (name == QLatin1String("efficiency") || name == QLatin1String("figure_of_merit") ||
                            name == QLatin1String("stalled") || name == QLatin1String("stability_margin") ||
                            name == QLatin1String("target_margin"));
}

// The unit a named value is shown in: a share's percent, else flowUnit's.
QuantityUnit shownUnit(const QString& name, const QString& unit, const Units& units, const QString& kind) {
  if (isShare(name, unit)) {
    return {QStringLiteral("%"), 0.01};
  }
  return flowUnit(unit, units, kind);
}

// Three significant digits, or every digit before the decimal point.
QString digits(double value) {
  const double size = std::abs(value);
  if (size < 1e-12) {
    return QStringLiteral("0");
  }
  const int before = static_cast<int>(std::floor(std::log10(size))) + 1;
  const int decimals = std::clamp(3 - before, 0, 6);
  const QString text = QString::number(value, 'f', decimals);
  // Rounded up over a power of ten ("9.996" is "10.0", not "10.00").
  const double rounded = std::abs(text.toDouble());
  if (decimals > 0 && rounded >= std::pow(10.0, before)) {
    return QString::number(value, 'f', decimals - 1);
  }
  return text;
}

QString noValue() { return QStringLiteral("–"); }

// "1.4 to 3.1 m": the two ends of a range, "npsh_low" and "npsh_high".
QString rangeText(const QString& name, double low, double high, const QString& unit, const Units& units,
                  const QString& kind) {
  if (!std::isfinite(low) || !std::isfinite(high)) {
    return noValue();
  }
  const QuantityUnit shown = shownUnit(name, unit, units, kind);
  return QCoreApplication::translate("FlowStudy", "%1 to %2")
      .arg(digits(toShown(low, shown)), withUnit(digits(toShown(high, shown)), shown.name));
}

// A number's column that is one end of a range, `end` "_low" or "_high",
// whose other end the columns have too: the range's own name ("npsh");
// empty for any other number.
QString rangeOf(const QString& name, const QLatin1String& end, const QJsonArray& columns) {
  if (!name.endsWith(end)) {
    return QString();
  }
  const QString range = name.left(name.size() - end.size());
  const QString other = range + (end == QLatin1String("_low") ? QLatin1String("_high") : QLatin1String("_low"));
  const bool both = std::any_of(columns.begin(), columns.end(), [&other](const QJsonValue& value) {
    return value.toObject().value(QStringLiteral("name")).toString() == other;
  });
  return both ? range : QString();
}

QString settingText(const QString& name, const QJsonValue& value, const QString& unit, const Units& units,
                    const QString& kind) {
  if (value.isBool()) {
    return value.toBool() ? QCoreApplication::translate("FlowStudy", "Yes") : QCoreApplication::translate("FlowStudy", "No");
  }
  if (value.isDouble()) {
    const QuantityUnit shown = shownUnit(name, unit, units, kind);
    return withUnit(QString::number(toShown(value.toDouble(), shown), 'g', 6), shown.name);
  }
  return value.isString() ? value.toString() : noValue();
}

QString axisTitle(const QString& name, const QString& unit) {
  return unit.isEmpty() ? name : QStringLiteral("%1 (%2)").arg(name, unit);
}

QString curveKey(const QJsonObject& curve) {
  return curve.value(QStringLiteral("name")).toString() + QLatin1Char('|') +
         curve.value(QStringLiteral("over")).toString();
}

double cellNumber(const QJsonObject& column, int row) {
  const QJsonValue value = column.value(QStringLiteral("values")).toArray().at(row);
  return value.isDouble() ? value.toDouble() : kNone;
}

} // namespace

const QStringList& flowKinds() {
  static const QStringList kinds = {QStringLiteral("aerodynamics"), QStringLiteral("propeller"),
                                    QStringLiteral("wind_turbine"), QStringLiteral("fan"),
                                    QStringLiteral("pump"),         QStringLiteral("airflow")};
  return kinds;
}

bool isFlowKind(const QString& kind) { return flowKinds().contains(kind); }

bool takesUnpicked(const QString& kind, bool mesh, bool reference) {
  return isFlowKind(kind) || (!mesh && !reference);
}

bool listsParameters(const QString& kind) {
  return isFlowKind(kind) || kind == QLatin1String("loudspeaker") || kind == QLatin1String("static");
}

bool solvesAtOnce(const QString& kind) { return isFlowKind(kind) && kind != QLatin1String("airflow"); }

ParameterKind parameterKind(const QString& unit) {
  static const QStringList lengths = {QStringLiteral("um"), QStringLiteral("mm"), QStringLiteral("cm"),
                                      QStringLiteral("m"),  QStringLiteral("km"), QStringLiteral("in"),
                                      QStringLiteral("ft"), QStringLiteral("yd"), QStringLiteral("mi"),
                                      QStringLiteral("mil")};
  static const QStringList angles = {QStringLiteral("rad"), QStringLiteral("deg"), QStringLiteral("grad")};
  return unit.isEmpty()           ? ParameterKind::Number
         : lengths.contains(unit) ? ParameterKind::Length
         : angles.contains(unit)  ? ParameterKind::Angle
                                  : ParameterKind::None;
}

QuantityUnit flowUnit(const QString& unit, const Units& units, const QString& kind) {
  if (unit == QLatin1String("mm")) {
    return units.length;
  }
  if (unit == QLatin1String("N")) {
    return units.force;
  }
  if (unit == QLatin1String("MPa")) {
    return units.stress;
  }
  if (unit == QStringLiteral("°C")) {
    return units.temperature;
  }
  if (!units.imperial) {
    if (unit == QLatin1String("W") && kind == QLatin1String("pump")) {
      return {QStringLiteral("kW"), 1000.0};
    }
    return {unit, 1.0};
  }
  if (unit == QLatin1String("L")) {
    return {QStringLiteral("ft³"), 28.316846592}; // 0.3048³ m³
  }
  if (unit == QLatin1String("mm/s")) {
    return {QStringLiteral("in/s"), 25.4};
  }
  // Exact by definition: the foot, the inch, the pound, the pound-force
  // (4.4482216152605 N), the US gallon (231 in³); the horsepower is 550
  // lbf·ft a second.
  constexpr double kFoot = 0.3048;
  constexpr double kPoundForce = 4.4482216152605;
  constexpr double kPsi = kPoundForce / (0.0254 * 0.0254); // Pa
  constexpr double kGallon = 231.0 * 0.0254 * 0.0254 * 0.0254; // m³
  if (unit == QStringLiteral("N·m")) {
    return {QStringLiteral("lbf·ft"), kPoundForce * kFoot};
  }
  if (unit == QLatin1String("W")) {
    return {QStringLiteral("hp"), 550.0 * kPoundForce * kFoot};
  }
  if (unit == QLatin1String("W/m")) {
    return {QStringLiteral("hp/ft"), 550.0 * kPoundForce};
  }
  if (unit == QLatin1String("N/m")) {
    return {QStringLiteral("lbf/ft"), kPoundForce / kFoot};
  }
  if (unit == QLatin1String("m/s")) {
    return {QStringLiteral("ft/s"), kFoot};
  }
  if (unit == QLatin1String("m")) {
    return {QStringLiteral("ft"), kFoot};
  }
  if (unit == QStringLiteral("mm²")) {
    return {QStringLiteral("in²"), 25.4 * 25.4};
  }
  // Air is sold by the cubic foot a minute and the inch of water (conventional,
  // 249.08891 Pa), a pump's water by the gallon and the psi.
  if (kind == QLatin1String("fan") && unit == QStringLiteral("m³/h")) {
    return {QStringLiteral("cfm"), kFoot * kFoot * kFoot * 60.0};
  }
  if (kind == QLatin1String("fan") && unit == QLatin1String("Pa")) {
    return {QStringLiteral("inH₂O"), 249.08891};
  }
  if (unit == QStringLiteral("m³/h")) {
    return {QStringLiteral("gpm"), kGallon * 60.0};
  }
  if (unit == QLatin1String("bar")) {
    return {QStringLiteral("psi"), kPsi / 1e5};
  }
  if (unit == QLatin1String("Pa")) {
    return {QStringLiteral("psi"), kPsi};
  }
  if (unit == QLatin1String("kg")) {
    return {QStringLiteral("lb"), 0.45359237};
  }
  return {unit, 1.0};
}

QString flowName(const QString& name, const QString& kind) {
  // The flow a pump's curves run over is any flow, not the best one.
  if (name == QLatin1String("flow") && kind == QLatin1String("over")) {
    return QCoreApplication::translate("FlowStudy", "Flow");
  }
  if (kind == QLatin1String("static")) {
    if (const QString words = staticName(name); !words.isEmpty()) {
      return words;
    }
  }
  for (const NamedKey& known : kNames) {
    if (name == QLatin1String(known.key)) {
      return QCoreApplication::translate("FlowStudy", known.name);
    }
  }
  QString words = name;
  words.replace(QLatin1Char('_'), QLatin1Char(' ')).replace(QLatin1Char('.'), QLatin1Char(' '));
  return words.isEmpty() ? words : words.at(0).toUpper() + words.mid(1);
}

QString flowText(const QString& name, double value, const QString& unit, const Units& units, const QString& kind) {
  if (!std::isfinite(value)) {
    return noValue();
  }
  const QuantityUnit shown = shownUnit(name, unit, units, kind);
  return withUnit(digits(toShown(value, shown)), shown.name);
}

// ---------------------------------------------------------------------------
// The comparison and the range

FlowComparison::FlowComparison(const QJsonObject& answer, const QString& kind)
    : m_kind(kind.isEmpty() ? answer.value(QStringLiteral("kind")).toString() : kind),
      m_present(answer.value(QStringLiteral("present")).toString()),
      m_rows(answer.value(QStringLiteral("rows")).toArray()),
      m_parameters(answer.value(QStringLiteral("parameters")).toArray()),
      m_settings(answer.value(QStringLiteral("settings")).toArray()),
      m_numbers(answer.value(QStringLiteral("numbers")).toArray()),
      m_curves(answer.value(QStringLiteral("curves")).toArray()),
      m_range(answer.value(QStringLiteral("range")).toArray()) {}

int FlowComparison::presentRow() const {
  for (int row = 0; row < rows(); ++row) {
    const QJsonObject entry = m_rows.at(row).toObject();
    if (entry.contains(QStringLiteral("kept")) && !entry.value(QStringLiteral("kept")).toBool()) {
      return row;
    }
  }
  return -1;
}

QString FlowComparison::rowName(int row) const {
  const QJsonObject entry = m_rows.at(row).toObject();
  if (!entry.contains(QStringLiteral("step"))) {
    return entry.value(QStringLiteral("name")).isString() ? entry.value(QStringLiteral("name")).toString()
                                                          : QCoreApplication::translate("FlowStudy", "Now");
  }
  // A step by its values, in the parameters' order where a solved step
  // gives it.
  const QJsonObject texts = entry.value(QStringLiteral("texts")).toObject();
  QStringList parts;
  QStringList seen;
  for (const QJsonValue& value : m_parameters) {
    const QString name = value.toObject().value(QStringLiteral("name")).toString();
    if (texts.contains(name)) {
      parts << texts.value(name).toString();
      seen << name;
    }
  }
  for (auto it = texts.begin(); it != texts.end(); ++it) {
    if (!seen.contains(it.key())) {
      parts << it.value().toString();
    }
  }
  return parts.isEmpty() ? QString::number(entry.value(QStringLiteral("step")).toInt())
                         : parts.join(QStringLiteral(", "));
}

QString FlowComparison::rowFailure(int row) const {
  return m_rows.at(row).toObject().value(QStringLiteral("failure")).toString();
}

double FlowComparison::number(const QString& name, int row) const {
  for (const QJsonValue& value : m_numbers) {
    const QJsonObject column = value.toObject();
    if (column.value(QStringLiteral("name")).toString() == name) {
      return cellNumber(column, row);
    }
  }
  return kNone;
}

QStringList FlowComparison::numberNames() const {
  QStringList names;
  for (const QJsonValue& value : m_numbers) {
    names << value.toObject().value(QStringLiteral("name")).toString();
  }
  return names;
}

std::vector<QStringList> FlowComparison::numberLines(int row, const Units& units) const {
  std::vector<QStringList> lines;
  if (row < 0 || row >= rows()) {
    return lines;
  }
  for (const QJsonValue& value : m_numbers) {
    const QJsonObject column = value.toObject();
    const double own = cellNumber(column, row);
    const QString name = column.value(QStringLiteral("name")).toString();
    if (!std::isfinite(own) || !rangeOf(name, QLatin1String("_high"), m_numbers).isEmpty()) {
      continue; // a range's end is on its start's line
    }
    const QString unit = column.value(QStringLiteral("unit")).toString();
    const QString range = rangeOf(name, QLatin1String("_low"), m_numbers);
    if (range.isEmpty()) {
      lines.push_back({flowName(name, m_kind), flowText(name, own, unit, units, m_kind)});
    } else {
      lines.push_back({flowName(range + QStringLiteral("_range"), m_kind),
                       rangeText(name, own, number(range + QStringLiteral("_high"), row), unit, units, m_kind)});
    }
  }
  return lines;
}

NoteTable FlowComparison::table(const Units& units, int best) const {
  NoteTable out;
  if (isEmpty()) {
    return out;
  }
  for (int row = 0; row < rows(); ++row) {
    out.columns << (row == best ? QCoreApplication::translate("FlowStudy", "%1 (best)").arg(rowName(row)) : rowName(row));
  }
  for (const QJsonValue& value : m_parameters) {
    const QJsonObject column = value.toObject();
    const QJsonArray texts = column.value(QStringLiteral("texts")).toArray();
    NoteTable::Line line;
    line.name = parameterName(column.value(QStringLiteral("name")).toString(), m_kind);
    for (int row = 0; row < rows(); ++row) {
      line.cells << (texts.at(row).isString() ? shownParameter(cellNumber(column, row), texts.at(row).toString(), units).text
                                              : noValue());
    }
    out.lines.push_back(line);
  }
  for (const QJsonValue& value : m_settings) {
    const QJsonObject column = value.toObject();
    if (!column.value(QStringLiteral("differs")).toBool()) {
      continue;
    }
    const QString name = column.value(QStringLiteral("name")).toString();
    const QJsonArray values = column.value(QStringLiteral("values")).toArray();
    NoteTable::Line line;
    line.name = flowName(name, m_kind);
    line.marked = true;
    line.tooltip = QCoreApplication::translate("FlowStudy", "This setting differs: the results differ by more than the design");
    for (int row = 0; row < rows(); ++row) {
      line.cells << settingText(name, values.at(row), column.value(QStringLiteral("unit")).toString(), units, m_kind);
    }
    out.lines.push_back(line);
  }
  for (const QJsonValue& value : m_numbers) {
    const QJsonObject column = value.toObject();
    const QString name = column.value(QStringLiteral("name")).toString();
    if (!rangeOf(name, QLatin1String("_high"), m_numbers).isEmpty()) {
      continue; // on its range's line
    }
    const QString unit = column.value(QStringLiteral("unit")).toString();
    const QString range = rangeOf(name, QLatin1String("_low"), m_numbers);
    NoteTable::Line line;
    line.name = flowName(range.isEmpty() ? name : range + QStringLiteral("_range"), m_kind);
    for (int row = 0; row < rows(); ++row) {
      const double own = cellNumber(column, row);
      line.cells << (range.isEmpty()
                         ? flowText(name, own, unit, units, m_kind)
                         : rangeText(name, own, number(range + QStringLiteral("_high"), row), unit, units, m_kind));
    }
    out.lines.push_back(line);
  }
  return out;
}

QStringList FlowComparison::differingSettings() const {
  QStringList names;
  for (const QJsonValue& value : m_settings) {
    const QJsonObject column = value.toObject();
    if (column.value(QStringLiteral("differs")).toBool()) {
      names << flowName(column.value(QStringLiteral("name")).toString(), m_kind);
    }
  }
  return names;
}

QStringList FlowComparison::warnings() const {
  QStringList all;
  for (const QJsonValue& value : m_rows) {
    for (const QJsonValue& warning : value.toObject().value(QStringLiteral("warnings")).toArray()) {
      if (!all.contains(warning.toString())) {
        all << warning.toString();
      }
    }
  }
  return all;
}

std::vector<FlowCurveChoice> FlowComparison::curves() const {
  // The numbers over the range's first parameter where the results have no
  // curves of their own: a static study's (mitcad#8144).
  if (m_curves.isEmpty()) {
    std::vector<FlowCurveChoice> numbers;
    if (!m_range.isEmpty()) {
      for (const QString& name : numberNames()) {
        numbers.push_back({name, flowName(name, m_kind)});
      }
    }
    return numbers;
  }
  QStringList overs;
  for (const QJsonValue& value : m_curves) {
    const QString over = value.toObject().value(QStringLiteral("over")).toString();
    if (!overs.contains(over)) {
      overs << over;
    }
  }
  std::vector<FlowCurveChoice> choices;
  for (const QJsonValue& value : m_curves) {
    const QJsonObject curve = value.toObject();
    const QString name = flowName(curve.value(QStringLiteral("name")).toString(), m_kind);
    // What it runs over where the curves do not all run over the same.
    choices.push_back({curveKey(curve),
                       overs.size() < 2
                           ? name
                           : QCoreApplication::translate("FlowStudy", "%1 (%2)")
                                 .arg(name, flowName(curve.value(QStringLiteral("over")).toString(),
                                                     QStringLiteral("over")))});
  }
  return choices;
}

QString FlowComparison::overSecond() const {
  const QString name = m_range.at(1).toObject().value(QStringLiteral("parameter")).toString();
  return m_curves.isEmpty() && !name.isEmpty() ? parameterName(name, m_kind) : QString();
}

int FlowComparison::chartLines() const {
  if (!m_curves.isEmpty()) {
    return rows();
  }
  const QString second = m_range.at(1).toObject().value(QStringLiteral("parameter")).toString();
  std::vector<double> values;
  for (const QJsonValue& row : m_rows) {
    const double value = row.toObject().value(QStringLiteral("values")).toObject().value(second).toDouble();
    if (std::find(values.begin(), values.end(), value) == values.end()) {
      values.push_back(value);
    }
  }
  return static_cast<int>(values.size());
}

NoteChart FlowComparison::rangeChart(const QString& key, const Units& units) const {
  NoteChart out;
  if (m_range.isEmpty() || m_numbers.isEmpty()) {
    return out;
  }
  QJsonObject column = m_numbers.first().toObject();
  for (const QJsonValue& value : m_numbers) {
    if (value.toObject().value(QStringLiteral("name")).toString() == key) {
      column = value.toObject();
      break;
    }
  }
  const auto varied = [this](qsizetype place) {
    return m_range.at(place).toObject().value(QStringLiteral("parameter")).toString();
  };
  const QString first = varied(0);
  const QString second = varied(1); // empty with one parameter
  const QString name = column.value(QStringLiteral("name")).toString();
  const QuantityUnit yUnit = shownUnit(name, column.value(QStringLiteral("unit")).toString(), units, m_kind);
  QString xUnit;
  // One line for each value of the second parameter, in the steps' order.
  std::vector<double> lines;
  for (int row = 0; row < rows(); ++row) {
    const double number = cellNumber(column, row);
    if (!std::isfinite(number)) {
      continue; // a step that failed has no point
    }
    const QJsonObject values = m_rows.at(row).toObject().value(QStringLiteral("values")).toObject();
    const QJsonObject texts = m_rows.at(row).toObject().value(QStringLiteral("texts")).toObject();
    const ShownParameter at =
        shownParameter(values.value(first).toDouble(), texts.value(first).toString(), units);
    xUnit = at.unit;
    const double of = values.value(second).toDouble();
    const auto known = std::find(lines.begin(), lines.end(), of);
    const std::size_t line = static_cast<std::size_t>(known - lines.begin());
    if (known == lines.end()) {
      lines.push_back(of);
      out.series.emplace_back();
      out.series.back().name =
          second.isEmpty() ? QString() : shownParameter(of, texts.value(second).toString(), units).text;
    }
    out.series[line].points.emplace_back(at.value, toShown(number, yUnit));
  }
  if (out.series.size() > static_cast<std::size_t>(chartRows())) {
    out.series.erase(out.series.begin(), out.series.end() - chartRows());
  }
  // A ring at each step: between two of them nothing was solved.
  for (NoteChartSeries& series : out.series) {
    series.marks = series.points;
  }
  out.xTitle = axisTitle(parameterName(first, m_kind), xUnit);
  out.yTitle = axisTitle(flowName(name, m_kind), yUnit.name);
  return out;
}

NoteChart FlowComparison::chart(const QString& key, const Units& units, int only) const {
  NoteChart out;
  if (m_curves.isEmpty()) {
    return rangeChart(key, units);
  }
  QJsonObject curve = m_curves.first().toObject();
  for (const QJsonValue& value : m_curves) {
    if (curveKey(value.toObject()) == key) {
      curve = value.toObject();
      break;
    }
  }
  const QString name = curve.value(QStringLiteral("name")).toString();
  const QString over = curve.value(QStringLiteral("over")).toString();
  const QuantityUnit yUnit = shownUnit(name, curve.value(QStringLiteral("unit")).toString(), units, m_kind);
  const QuantityUnit xUnit = shownUnit(over, curve.value(QStringLiteral("over_unit")).toString(), units, m_kind);
  out.xTitle = axisTitle(flowName(over, QStringLiteral("over")), xUnit.name);
  out.yTitle = axisTitle(flowName(name, m_kind), yUnit.name);
  // A loudspeaker's curves (mitcad#7998).
  out.frequencies = over == QLatin1String("frequency");
  const QJsonArray lines = curve.value(QStringLiteral("lines")).toArray();
  std::vector<int> shown;
  for (int row = 0; row < rows() && row < lines.size(); ++row) {
    if (lines.at(row).isObject() && (only < 0 || only == row)) {
      shown.push_back(row);
    }
  }
  // The last ones: the present result is always the last.
  if (shown.size() > static_cast<std::size_t>(chartRows())) {
    shown.erase(shown.begin(), shown.end() - chartRows());
  }
  for (const int row : shown) {
    const QJsonObject line = lines.at(row).toObject();
    const QJsonArray xs = line.value(QStringLiteral("x")).toArray();
    const QJsonArray ys = line.value(QStringLiteral("y")).toArray();
    NoteChartSeries series;
    // A chart of one row needs no legend.
    series.name = only < 0 ? rowName(row) : QString();
    for (qsizetype i = 0; i < std::min(xs.size(), ys.size()); ++i) {
      series.points.emplace_back(toShown(xs.at(i).toDouble(), xUnit), toShown(ys.at(i).toDouble(), yUnit));
    }
    // The place the numbers belong to: the flight speed set, the best flow.
    double at = number(over, row);
    for (const QJsonValue& value : m_settings) {
      if (std::isfinite(at)) {
        break;
      }
      const QJsonObject setting = value.toObject();
      if (setting.value(QStringLiteral("name")).toString() == over) {
        at = cellNumber(setting, row);
      }
    }
    const double there = number(name, row);
    if (std::isfinite(at) && std::isfinite(there)) {
      series.marks.emplace_back(toShown(at, xUnit), toShown(there, yUnit));
    }
    out.series.push_back(std::move(series));
  }
  return out;
}

// ---------------------------------------------------------------------------
// The range in words

QString durationText(double seconds) {
  if (!std::isfinite(seconds) || seconds < 1.0) {
    return QCoreApplication::translate("FlowStudy", "less than a second");
  }
  const double minutes = seconds / 60.0;
  if (minutes < 1.5) {
    return keptTogether(QCoreApplication::translate("FlowStudy", "%1 s").arg(static_cast<int>(std::lround(seconds))));
  }
  const int whole = static_cast<int>(std::lround(minutes));
  return keptTogether(whole < 60
                          ? QCoreApplication::translate("FlowStudy", "%1 min").arg(whole)
                          : QCoreApplication::translate("FlowStudy", "%1 h %2 min").arg(whole / 60).arg(whole % 60));
}

QString rangeEstimateText(const QJsonObject& estimate) {
  const int steps = estimate.value(QStringLiteral("steps")).toInt();
  if (steps <= 0) {
    return QString();
  }
  const QJsonValue seconds = estimate.value(QStringLiteral("seconds"));
  if (!seconds.isDouble()) {
    return QCoreApplication::translate("FlowStudy", "%n step(s)", nullptr, steps);
  }
  // Under a second durationText has words, not a value with its unit: a
  // sentence of its own.
  if (seconds.toDouble() < 1.0) {
    return QCoreApplication::translate("FlowStudy", "%n step(s), less than a second", nullptr, steps);
  }
  //: %n the steps of a range, %1 the time they take with its unit ("12 s").
  return QCoreApplication::translate("FlowStudy", "%n step(s), about %1", nullptr, steps)
      .arg(durationText(seconds.toDouble()));
}

QString rangeAddsText(int steps, const QStringList& added) {
  //: %n the steps of a range, %1 the names of the parameters that are added.
  return QCoreApplication::translate(
             "FlowStudy", "%n step(s). Solve Range also adds %1 to the study's design parameters.", nullptr, steps)
      .arg(added.join(QStringLiteral(", ")));
}

QString rangeSolvingText(const QString& study, const QJsonObject& progress) {
  const int steps = progress.value(QStringLiteral("steps")).toInt();
  const QString now = QString::number(std::min(progress.value(QStringLiteral("done")).toInt() + 1, steps));
  const QString all = QString::number(steps);
  const QJsonValue left = progress.value(QStringLiteral("seconds_left"));
  if (!left.isDouble()) {
    //: %1 the study, %2 the number of the step solved now, %3 how many there are.
    return QCoreApplication::translate("FlowStudy", "Solving %1's range: step %2 of %3").arg(study, now, all);
  }
  if (left.toDouble() < 1.0) {
    //: %1 the study, %2 the number of the step solved now, %3 how many there are.
    return QCoreApplication::translate("FlowStudy",
                                       "Solving %1's range: step %2 of %3, less than a second left")
        .arg(study, now, all);
  }
  //: %1 the study, %2 the number of the step solved now, %3 how many there are, %4 a time with its unit ("12 s").
  return QCoreApplication::translate("FlowStudy", "Solving %1's range: step %2 of %3, about %4 left")
      .arg(study, now, all, durationText(left.toDouble()));
}

} // namespace mitcad::simulate
