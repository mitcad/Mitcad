// SPDX-License-Identifier: MIT
// The sections read off an aircraft (mitcad#6073): see AircraftSections.hpp.
#include "AircraftSections.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>

#include <QCoreApplication>
#include <QJsonArray>

namespace mitcad::simulate {
namespace {

constexpr double kDegree = 3.14159265358979323846 / 180.0;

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

double dot(const FlowPoint3& a, const FlowPoint3& b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }

FlowPoint3 moved(const FlowPoint3& at, const FlowPoint3& way, double by) {
  return {at[0] + by * way[0], at[1] + by * way[1], at[2] + by * way[2]};
}

QString percentText(double share) { return localNumber(100.0 * share, 0); }

} // namespace

QString aircraftLength(double mm, int decimals, const Units& units) {
  return withUnit(localNumber(toShown(mm, units.length), decimals), units.length.name);
}

QString sectionPlace(double at) {
  // The percent sign stays in the text: some languages write it first.
  return QCoreApplication::translate("SimulationAero", "%1\u00a0% of the way out").arg(percentText(at));
}

FlowScene sectionScene(const QJsonObject& read, const QString& surface, double at, const Units& units) {
  FlowScene scene;
  const QJsonObject axes = read.value(QStringLiteral("axes")).toObject();
  FlowPoint3 forward{};
  FlowPoint3 right{};
  FlowPoint3 up{};
  if (!pointOf(axes.value(QStringLiteral("forward")), forward) || !pointOf(axes.value(QStringLiteral("right")), right) ||
      !pointOf(axes.value(QStringLiteral("up")), up)) {
    return scene;
  }
  const FlowPoint3 aft{-forward[0], -forward[1], -forward[2]};
  for (const QJsonValue& value : read.value(QStringLiteral("surfaces")).toArray()) {
    const QJsonObject own = value.toObject();
    const QString name = own.value(QStringLiteral("name")).toString();
    const QJsonArray stations = own.value(QStringLiteral("stations")).toArray();
    // A section's thickness stands square to the surface's span line.
    FlowPoint3 thick = up;
    FlowPoint3 first{};
    FlowPoint3 last{};
    if (stations.size() > 1 && pointOf(stations.first().toObject().value(QStringLiteral("leading_edge")), first) &&
        pointOf(stations.last().toObject().value(QStringLiteral("leading_edge")), last)) {
      const FlowPoint3 way = moved(last, first, -1.0);
      const double across = dot(way, right);
      const double upward = dot(way, up);
      const double length = std::hypot(across, upward);
      if (length > 0.0) {
        const double side = across < 0.0 ? -1.0 : 1.0;
        thick = moved({right[0] * -side * upward / length, right[1] * -side * upward / length,
                       right[2] * -side * upward / length},
                      up, side * across / length);
      }
    }
    // The chosen section: the one nearest to `at`.
    qsizetype chosen = -1;
    double best = 2.0;
    for (qsizetype i = 0; name == surface && i < stations.size(); ++i) {
      const double off = std::abs(stations.at(i).toObject().value(QStringLiteral("at")).toDouble() - at);
      if (off < best) {
        best = off;
        chosen = i;
      }
    }
    for (qsizetype i = 0; i < stations.size(); ++i) {
      const QJsonObject station = stations.at(i).toObject();
      FlowPoint3 nose{};
      if (!pointOf(station.value(QStringLiteral("leading_edge")), nose)) {
        continue;
      }
      const double chord = station.value(QStringLiteral("chord")).toDouble();
      const double twist = station.value(QStringLiteral("twist")).toDouble();
      const double c = std::cos(twist * kDegree);
      const double s = std::sin(twist * kDegree);
      FlowLine line;
      for (const QJsonValue& corner : station.value(QStringLiteral("outline")).toArray()) {
        const QJsonArray xy = corner.toArray();
        const double x = xy.at(0).toDouble();
        const double y = xy.at(1).toDouble();
        // The nose up turns the tail down.
        line.points.push_back(moved(moved(nose, aft, chord * (x * c + y * s)), thick, chord * (y * c - x * s)));
      }
      if (line.points.size() < 3) {
        continue;
      }
      line.points.push_back(line.points.front());
      scene.lines.push_back(line);
      if (i != chosen) {
        continue;
      }
      const QString place = percentText(station.value(QStringLiteral("at")).toDouble());
      FlowMark mark;
      mark.kind = FlowMark::Kind::Ball;
      mark.at = nose;
      mark.caption = QCoreApplication::translate("SimulationAero", "%1, %2: chord %3, twist %4°")
                         .arg(name, withUnit(place, QStringLiteral("%")),
                              aircraftLength(chord, units.imperial ? 2 : 1, units), localNumber(twist, 1));
      scene.marks.push_back(mark);
    }
  }
  return scene;
}

} // namespace mitcad::simulate
