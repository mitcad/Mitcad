// SPDX-License-Identifier: MIT
// The flow studies' shared logic: see FlowStudy.hpp.
#include "FlowStudy.hpp"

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
                                    QStringLiteral("pump"), QStringLiteral("airflow")};
  return kinds;
}

bool isFlowKind(const QString& kind) { return flowKinds().contains(kind); }

bool takesUnpicked(const QString& kind, bool mesh, bool reference) {
  return isFlowKind(kind) || (!mesh && !reference);
}

bool listsParameters(const QString& kind) { return isFlowKind(kind) || kind == QLatin1String("loudspeaker"); }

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
      m_curves(answer.value(QStringLiteral("curves")).toArray()) {}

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
    line.name = column.value(QStringLiteral("name")).toString();
    for (int row = 0; row < rows(); ++row) {
      line.cells << (texts.at(row).isString() ? texts.at(row).toString() : noValue());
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

NoteChart FlowComparison::chart(const QString& key, const Units& units, int only) const {
  NoteChart out;
  if (m_curves.isEmpty()) {
    return out;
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
