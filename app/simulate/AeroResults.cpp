// SPDX-License-Identifier: MIT
// An aerodynamics study's results in the Simulate workspace (mitcad#6073):
// see AeroResults.hpp.
#include "AeroResults.hpp"

#include "FlowStudy.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <map>

#include <QCoreApplication>

namespace mitcad::simulate {
namespace {

QString said(const ModelWords& words, const QString& text) { return words ? words(text) : text; }

QString shown(double value, int decimals) { return localNumber(value, decimals); }

QString lengthText(double mm, const Units& units) {
  return withUnit(shown(toShown(mm, units.length), units.imperial ? 3 : 1), units.length.name);
}

QString forceText(double newtons, const Units& units) {
  const double value = toShown(newtons, units.force);
  return withUnit(shown(value, std::abs(value) < 10.0 ? 2 : 1), units.force.name);
}

bool pointOf(const QJsonValue& value, FlowPoint3& point) {
  const QJsonArray at = value.toArray();
  if (at.size() != 3) {
    return false;
  }
  for (int k = 0; k < 3; ++k) {
    point[static_cast<std::size_t>(k)] = at.at(k).toDouble();
  }
  return true;
}

FlowPoint3 moved(const FlowPoint3& at, const FlowPoint3& way, double by) {
  return {at[0] + by * way[0], at[1] + by * way[1], at[2] + by * way[2]};
}

double apart(const FlowPoint3& a, const FlowPoint3& b) {
  return std::hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
}

double dot(const FlowPoint3& a, const FlowPoint3& b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }

} // namespace

QString aeroBalanceLine(const QJsonObject& results, const Units& units) {
  const QJsonValue ahead = results.value(QStringLiteral("ahead_of_neutral_point"));
  const QJsonValue margin = results.value(QStringLiteral("stability_margin"));
  if (!ahead.isDouble() || !margin.isDouble()) {
    return QCoreApplication::translate("SimulationAero",
                                       "The balance is not known: give the bodies materials or type a mass.");
  }
  const QString percent = shown(100.0 * std::abs(margin.toDouble()), 1);
  const QString way = lengthText(std::abs(ahead.toDouble()), units);
  // The percent sign stays in the sentences: some languages write it first.
  return margin.toDouble() > 0.0
             ? QCoreApplication::translate("SimulationAero",
                                           "Stable: the center of gravity is %1 in front of the neutral point, "
                                           "%2\u00a0% of the mean chord.")
                   .arg(way, percent)
             : QCoreApplication::translate("SimulationAero",
                                           "Not stable: the center of gravity is %1 behind the neutral point, "
                                           "%2\u00a0% of the mean chord.")
                   .arg(way, percent);
}

QStringList aeroWordLines(const QJsonObject& results, const Units& units, const ModelWords& words) {
  QStringList lines{aeroBalanceLine(results, units)};
  const QString first = results.value(QStringLiteral("stall")).toObject().value(QStringLiteral("first")).toString();
  if (!first.isEmpty()) {
    const QString text = said(words, first);
    lines << (text.endsWith(QLatin1Char('.')) ? text : text + QLatin1Char('.'));
  }
  const QJsonObject advice = results.value(QStringLiteral("balance_advice")).toObject();
  for (const char* key : {"text", "note"}) {
    const QString text = advice.value(QLatin1String(key)).toString();
    if (!text.isEmpty()) {
      lines << said(words, text);
    }
  }
  return lines;
}

QJsonObject AeroFlight::json() const {
  QJsonObject deflections;
  for (const auto& [name, value] : controls) {
    deflections.insert(name, value);
  }
  return {{QStringLiteral("speed"), speed},
          {QStringLiteral("angle"), angle},
          {QStringLiteral("sideslip"), sideslip},
          {QStringLiteral("controls"), deflections}};
}

AeroFlight AeroFlight::of(const QJsonObject& flight) {
  AeroFlight result;
  result.speed = flight.value(QStringLiteral("speed")).toDouble();
  result.angle = flight.value(QStringLiteral("angle")).toDouble();
  result.sideslip = flight.value(QStringLiteral("sideslip")).toDouble();
  const QJsonObject deflections = flight.value(QStringLiteral("controls")).toObject();
  for (auto it = deflections.begin(); it != deflections.end(); ++it) {
    result.controls.emplace_back(it.key(), it.value().toDouble());
  }
  return result;
}

bool AeroFlight::same(const AeroFlight& other) const {
  const auto alike = [](double a, double b) { return std::abs(a - b) < 0.005; };
  if (!alike(speed, other.speed) || !alike(angle, other.angle) || !alike(sideslip, other.sideslip) ||
      controls.size() != other.controls.size()) {
    return false;
  }
  return std::all_of(controls.begin(), controls.end(), [&](const std::pair<QString, double>& own) {
    return std::any_of(other.controls.begin(), other.controls.end(), [&](const std::pair<QString, double>& theirs) {
      return own.first == theirs.first && alike(own.second, theirs.second);
    });
  });
}

QStringList aeroFlightLines(const QJsonObject& forces, const Units& units) {
  QStringList lines;
  const QJsonObject of = forces.value(QStringLiteral("forces")).toObject();
  if (of.isEmpty()) {
    return lines;
  }
  const auto value = [&of](const char* key) { return of.value(QLatin1String(key)).toDouble(); };
  lines << QCoreApplication::translate("SimulationAero", "Lift %1, drag %2, lift-to-drag ratio %3")
               .arg(forceText(value("lift"), units), forceText(value("drag"), units),
                    shown(forces.value(QStringLiteral("lift_to_drag")).toDouble(), 1));
  const QJsonValue load = forces.value(QStringLiteral("load_factor"));
  if (load.isDouble()) {
    lines << QCoreApplication::translate("SimulationAero", "The lift is %1 times the weight")
                 .arg(shown(load.toDouble(), 2));
  }
  // Moments below a thousandth of a newton meter are the balance's rounding.
  const auto turning = [&units](double moment, const QString& positive, const QString& negative) {
    const double size = std::abs(moment);
    if (size < 5e-4) {
      return QString();
    }
    return QCoreApplication::translate("SimulationAero", "%1 %2")
        .arg(moment > 0.0 ? positive : negative,
             withUnit(shown(toShown(1000.0 * size, units.moment), units.imperial ? 2 : 0), units.moment.name));
  };
  QStringList turns;
  for (const QString& text :
       {turning(value("pitch"), QCoreApplication::translate("SimulationAero", "nose up"),
                QCoreApplication::translate("SimulationAero", "nose down")),
        turning(value("roll"), QCoreApplication::translate("SimulationAero", "rolls to the right"),
                QCoreApplication::translate("SimulationAero", "rolls to the left")),
        turning(value("yaw"), QCoreApplication::translate("SimulationAero", "nose to the right"),
                QCoreApplication::translate("SimulationAero", "nose to the left"))}) {
    if (!text.isEmpty()) {
      turns << text;
    }
  }
  lines << (turns.isEmpty()
                ? QCoreApplication::translate("SimulationAero", "Balanced: nothing turns the aircraft")
                : QCoreApplication::translate("SimulationAero", "Turning: %1").arg(turns.join(QStringLiteral(", "))));
  const QJsonValue left = forces.value(QStringLiteral("stall_margin"));
  if (left.isDouble()) {
    lines << (left.toDouble() < 0.0
                  ? QCoreApplication::translate("SimulationAero", "A part of the aircraft is past its stall")
                  : QCoreApplication::translate("SimulationAero",
                                                "The part nearest to its stall has %1\u00a0% of its lift left")
                        .arg(shown(100.0 * left.toDouble(), 0)));
  }
  return lines;
}

void addAeroMarks(FlowScene& scene, const QJsonObject& results) {
  const QJsonObject spread = results.value(QStringLiteral("neutral_spread")).toObject();
  FlowPoint3 at{};
  if (pointOf(results.value(QStringLiteral("neutral_point")), at)) {
    scene.marks.push_back(
        {FlowMark::Kind::Ring, at, QCoreApplication::translate("SimulationAero", "Neutral point")});
  }
  FlowPoint3 front{};
  FlowPoint3 rear{};
  if (pointOf(spread.value(QStringLiteral("front")), front) && pointOf(spread.value(QStringLiteral("rear")), rear)) {
    FlowLine line;
    line.points = {front, rear};
    scene.lines.push_back(line);
  }
  if (!pointOf(results.value(QStringLiteral("center_of_gravity")), at)) {
    return;
  }
  scene.marks.push_back(
      {FlowMark::Kind::Ball, at, QCoreApplication::translate("SimulationAero", "Center of gravity")});
  FlowPoint3 wanted{};
  const QJsonObject advice = results.value(QStringLiteral("balance_advice")).toObject();
  if (pointOf(advice.value(QStringLiteral("center_of_gravity")), wanted) && apart(at, wanted) >= 1.0) {
    scene.marks.push_back(
        {FlowMark::Kind::Ring, wanted, QCoreApplication::translate("SimulationAero", "Wanted center of gravity")});
  }
}

int addLiftBand(FlowScene& scene, const QJsonArray& strips, const QJsonObject& axes, double share) {
  FlowPoint3 right{};
  FlowPoint3 up{};
  if (!pointOf(axes.value(QStringLiteral("right")), right) || !pointOf(axes.value(QStringLiteral("up")), up)) {
    return 0;
  }
  struct Strip {
    FlowPoint3 at{};
    double lift = 0.0;
  };
  // Each surface's strips in the order given: from one tip to the other.
  std::vector<QString> order;
  std::map<QString, std::vector<Strip>> surfaces;
  FlowPoint3 low{};
  FlowPoint3 high{};
  bool any = false;
  double most = 0.0;
  for (const QJsonValue& value : strips) {
    const QJsonObject row = value.toObject();
    Strip strip;
    if (!pointOf(row.value(QStringLiteral("at")), strip.at)) {
      continue;
    }
    strip.lift = row.value(QStringLiteral("lift_per_span")).toDouble();
    most = std::max(most, std::abs(strip.lift));
    for (std::size_t k = 0; k < 3; ++k) {
      low[k] = any ? std::min(low[k], strip.at[k]) : strip.at[k];
      high[k] = any ? std::max(high[k], strip.at[k]) : strip.at[k];
    }
    any = true;
    const QString name = row.value(QStringLiteral("surface")).toString();
    if (surfaces.find(name) == surfaces.end()) {
      order.push_back(name);
    }
    surfaces[name].push_back(strip);
  }
  if (!any || !(most > 0.0)) {
    return 0;
  }
  const double size = share * apart(low, high);
  int drawn = 0;
  for (const QString& name : order) {
    const std::vector<Strip>& own = surfaces[name];
    // A surface that reaches farther up than across is a fin: its lift
    // pushes sideways.
    double across = 0.0;
    double upward = 0.0;
    for (const Strip& strip : own) {
      const FlowPoint3 way{strip.at[0] - own.front().at[0], strip.at[1] - own.front().at[1],
                           strip.at[2] - own.front().at[2]};
      across = std::max(across, std::abs(dot(way, right)));
      upward = std::max(upward, std::abs(dot(way, up)));
    }
    const FlowPoint3& out = upward > across ? right : up;
    FlowLine top;
    for (const Strip& strip : own) {
      const FlowPoint3 tip = moved(strip.at, out, size * strip.lift / most);
      top.points.push_back(tip);
      FlowLine down;
      down.points = {strip.at, tip};
      scene.lines.push_back(down);
      ++drawn;
    }
    if (top.points.size() > 1) {
      scene.lines.push_back(top);
    }
  }
  return drawn;
}

QString stripKey(const QString& quantity) {
  return quantity == QLatin1String("section_lift") ? QStringLiteral("lift") : quantity;
}

std::vector<float> valuesAlong(const QJsonArray& along, const QJsonArray& strips, const QString& quantity) {
  std::vector<double> values;
  values.reserve(static_cast<std::size_t>(strips.size()));
  for (const QJsonValue& strip : strips) {
    const QJsonValue value = strip.toObject().value(quantity);
    if (!value.isDouble()) {
      return {};
    }
    values.push_back(value.toDouble());
  }
  if (along.size() % 3 != 0) {
    return {};
  }
  std::vector<float> found;
  found.reserve(static_cast<std::size_t>(along.size() / 3));
  const int count = static_cast<int>(values.size());
  for (qsizetype k = 0; k + 2 < along.size(); k += 3) {
    const int first = along.at(k).toInt(-1);
    const int second = along.at(k + 1).toInt(-1);
    if (first < 0 || second < 0 || first >= count || second >= count) {
      return {};
    }
    const double a = values[static_cast<std::size_t>(first)];
    const double b = values[static_cast<std::size_t>(second)];
    found.push_back(static_cast<float>(a + along.at(k + 2).toDouble() * (b - a)));
  }
  return found;
}

void showStallInPercent(ResultsMesh& mesh) {
  if (mesh.quantity != QLatin1String("stall_margin") || !mesh.unit.isEmpty()) {
    return;
  }
  for (float& value : mesh.values) {
    value *= 100.0f;
  }
  mesh.min *= 100.0;
  mesh.max *= 100.0;
  mesh.unit = QStringLiteral("%");
  mesh.fixedRange = true;
  mesh.rangeMin = 0.0;
  mesh.rangeMax = 100.0;
}

QString aeroFlightLegend(double speed, double angle, const Units& units) {
  const QuantityUnit unit = flowUnit(QStringLiteral("m/s"), units);
  return QCoreApplication::translate("SimulationAero", "%1, angle of attack %2°")
      .arg(withUnit(shown(toShown(speed, unit), 1), unit.name), shown(angle, 1));
}

} // namespace mitcad::simulate
