// SPDX-License-Identifier: MIT
// A drawing sketch's plane on the sheet (mitcad#5845, SketchSheetMap.hpp).
#include "SketchSheetMap.hpp"

#include <cmath>

#include <QJsonArray>
#include <QJsonValue>

namespace mitcad::drawings {
namespace {

constexpr double kRadiansPerDegree = 3.14159265358979323846 / 180.0;

QPointF turnedBy(const QPointF& p, double degrees) {
  if (degrees == 0.0) {
    return p;
  }
  const double s = std::sin(degrees * kRadiansPerDegree);
  const double c = std::cos(degrees * kRadiansPerDegree);
  return {c * p.x() - s * p.y(), s * p.x() + c * p.y()};
}

QPointF pointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return {xy.at(0).toDouble(), xy.at(1).toDouble()};
}

} // namespace

SketchSheetMap SketchSheetMap::fromJson(const QJsonObject& map) {
  SketchSheetMap read;
  read.scale = map.value(QStringLiteral("scale")).toDouble(1.0);
  if (!(read.scale > 0.0) || !std::isfinite(read.scale)) {
    read.scale = 1.0;
  }
  read.anchor = pointOf(map.value(QStringLiteral("anchor")));
  read.place = pointOf(map.value(QStringLiteral("place")));
  read.turn = map.value(QStringLiteral("turn")).toDouble(0.0);
  if (!std::isfinite(read.turn)) {
    read.turn = 0.0;
  }
  return read;
}

QPointF SketchSheetMap::toSheet(const QPointF& sketch) const {
  return place + (turnedBy(sketch, turn) - anchor) * scale;
}

QPointF SketchSheetMap::toSketch(const QPointF& sheet) const {
  return turnedBy((sheet - place) / scale + anchor, -turn);
}

QPointF SketchSheetMap::alongSheet(const QPointF& sketch) const { return turnedBy(sketch, turn) * scale; }

QString SketchSheetMap::describe() const {
  return QStringLiteral("scale %1, turn %2, anchor %3,%4, place %5,%6")
      .arg(scale, 0, 'g', 6)
      .arg(turn, 0, 'g', 6)
      .arg(anchor.x(), 0, 'f', 3)
      .arg(anchor.y(), 0, 'f', 3)
      .arg(place.x(), 0, 'f', 3)
      .arg(place.y(), 0, 'f', 3);
}

bool SketchSheetMap::operator==(const SketchSheetMap& other) const {
  return scale == other.scale && anchor == other.anchor && place == other.place && turn == other.turn;
}

} // namespace mitcad::drawings
