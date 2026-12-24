// SPDX-License-Identifier: MIT
#include "Sketch3dMove.hpp"

#include <cmath>
#include <cstddef>

#include <QJsonArray>

namespace mitcad::sketch {

QString placePick3(const Xyz& at) {
  return QStringLiteral("@%1,%2,%3").arg(at[0], 0, 'g', 17).arg(at[1], 0, 'g', 17).arg(at[2], 0, 'g', 17);
}

std::optional<Xyz> pickedPlace3(const QString& id) {
  if (!id.startsWith(QLatin1Char('@'))) {
    return std::nullopt;
  }
  const QStringList parts = id.mid(1).split(QLatin1Char(','));
  if (parts.size() != 3) {
    return std::nullopt;
  }
  Xyz at{};
  for (int i = 0; i < 3; ++i) {
    bool ok = false;
    const double value = parts.at(i).toDouble(&ok);
    if (!ok || !std::isfinite(value)) {
      return std::nullopt;
    }
    at[static_cast<std::size_t>(i)] = value;
  }
  return at;
}

std::optional<Xyz> pickPlace3(const Sketch3dModel& model, const QString& id) {
  if (const Sketch3dPoint* point = model.point(id)) {
    return point->at;
  }
  return pickedPlace3(id);
}

QJsonValue pickInput3(const QString& id) {
  if (const auto at = pickedPlace3(id)) {
    return QJsonArray{(*at)[0], (*at)[1], (*at)[2]};
  }
  return id;
}

QString pointPositions3(const Sketch3dModel& model, const QStringList& entities) {
  // No "-0.000" for a coordinate the solver left a hair below zero.
  const auto coordinate = [](double v) { return QString::number(std::abs(v) < 5e-4 ? 0.0 : v, 'f', 3); };
  QStringList wanted;
  for (const QString& id : entities) {
    if (const Sketch3dCurve* curve = model.curve(id)) {
      wanted += curve->points;
    } else {
      wanted << id;
    }
  }
  // In the sketch's order: a curve lists its points in no order of its own
  // (Sketch3dModel::read collects a line's end before its start).
  QStringList shown;
  for (const Sketch3dPoint& point : model.points) {
    if (wanted.contains(point.id)) {
      shown << QStringLiteral("%1 (%2, %3, %4)")
                   .arg(point.id, coordinate(point.at[0]), coordinate(point.at[1]), coordinate(point.at[2]));
    }
  }
  return shown.isEmpty() ? QStringLiteral("none") : shown.join(QStringLiteral(", "));
}

} // namespace mitcad::sketch
