// SPDX-License-Identifier: MIT
#include "ViewPlacingPreview.hpp"

#include <array>
#include <cmath>
#include <cstddef>

#include <QJsonArray>
#include <QJsonValue>

namespace mitcad::drawings {

namespace {

std::optional<QPointF> pointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  if (xy.size() != 2 || !xy.at(0).isDouble() || !xy.at(1).isDouble()) {
    return std::nullopt;
  }
  return QPointF(xy.at(0).toDouble(), xy.at(1).toDouble());
}

QString number(double value) { return QString::number(value, 'f', 1); }

} // namespace

std::optional<ViewPlacingPreview> ViewPlacingPreview::fromAnswer(const QJsonObject& answer) {
  const std::optional<QPointF> place = pointOf(answer.value(QStringLiteral("place")));
  const std::optional<QPointF> offset = pointOf(answer.value(QStringLiteral("offset")));
  const QJsonArray corners = answer.value(QStringLiteral("box")).toArray();
  if (!place || !offset || corners.size() != 2) {
    return std::nullopt;
  }
  const std::optional<QPointF> low = pointOf(corners.at(0));
  const std::optional<QPointF> high = pointOf(corners.at(1));
  if (!low || !high) {
    return std::nullopt;
  }
  ViewPlacingPreview preview;
  preview.type = answer.value(QStringLiteral("type")).toString();
  preview.view = answer.value(QStringLiteral("view")).toInt();
  preview.place = *place;
  preview.offset = *offset;
  preview.box = QRectF(*low, *high).normalized();
  preview.scale = answer.value(QStringLiteral("scale")).toDouble();
  preview.grid = answer.value(QStringLiteral("grid")).toDouble();
  const QString motion = answer.value(QStringLiteral("motion")).toString();
  if (motion == QStringLiteral("along")) {
    const std::optional<QPointF> along = pointOf(answer.value(QStringLiteral("along")));
    const double length = along ? std::hypot(along->x(), along->y()) : 0.0;
    if (length > 0.0) {
      preview.motion = Motion::Along;
      preview.along = *along / length;
    }
  } else if (motion == QStringLiteral("fixed")) {
    preview.motion = Motion::Fixed;
  }
  preview.side = answer.value(QStringLiteral("side")).toString();
  const QJsonArray lines = answer.value(QStringLiteral("lines")).toArray();
  preview.lines.reserve(lines.size());
  for (const QJsonValue& line : lines) {
    QVector<QPointF> points;
    const QJsonArray xs = line.toArray();
    points.reserve(xs.size());
    for (const QJsonValue& p : xs) {
      if (const std::optional<QPointF> q = pointOf(p)) {
        points.append(*q);
      }
    }
    if (points.size() >= 2) {
      preview.points += static_cast<int>(points.size());
      preview.lines.append(points);
    }
  }
  preview.thinned = answer.value(QStringLiteral("thinned")).toBool();
  return preview;
}

QPointF ViewPlacingPreview::placeFor(const QPointF& at, bool snaps) const {
  if (motion == Motion::Fixed) {
    return place;
  }
  QPointF p = at + offset;
  if (snaps && grid > 0.0) {
    p = QPointF(std::round(p.x() / grid) * grid, std::round(p.y() / grid) * grid);
  }
  if (motion == Motion::Along) {
    const QPointF d = p - place;
    const double t = d.x() * along.x() + d.y() * along.y();
    return place + along * t;
  }
  return p;
}

QString ViewPlacingPreview::describe() const {
  return QStringLiteral("%1 at %2,%3, %4 x %5 mm, scale %6, %7 lines%8")
      .arg(type, number(place.x()), number(place.y()), number(box.width()), number(box.height()))
      .arg(scale, 0, 'g', 6)
      .arg(lines.size())
      .arg(thinned ? QStringLiteral(" (thinned)") : QString());
}

QString projectedSideTowards(const QPointF& parentMiddle, const QPointF& at) {
  static const std::array<const char*, 8> sides = {"right", "above_right", "above",      "above_left",
                                                   "left",  "below_left",  "below",      "below_right"};
  constexpr double kPi = 3.14159265358979323846;
  const double angle = std::atan2(at.y() - parentMiddle.y(), at.x() - parentMiddle.x()) * 180.0 / kPi;
  const auto sector = static_cast<long long>(std::floor((angle + 360.0 + 22.5) / 45.0)) % 8;
  return QString::fromLatin1(sides[static_cast<std::size_t>(sector)]);
}

int sideOfEdge(const QPointF& from, const QPointF& to, const QPointF& at) {
  const QPointF d = to - from;
  const QPointF v = at - from;
  const double cross = d.x() * v.y() - d.y() * v.x();
  return cross > 0.0 ? 1 : cross < 0.0 ? -1 : 0;
}

} // namespace mitcad::drawings
