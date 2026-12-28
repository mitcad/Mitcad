// SPDX-License-Identifier: MIT
#include "SelectionPair.hpp"

#include <cmath>
#include <optional>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonValue>
#include <QtMath>

namespace mitcad {

namespace {

QString row(const QString& label, const QString& value) {
  return QStringLiteral("%1: <b>%2</b>").arg(label.toHtmlEscaped(), value.toHtmlEscaped());
}

std::optional<double> number(const QJsonObject& from, const QString& key) {
  const QJsonValue value = from.value(key);
  if (!value.isDouble() || !std::isfinite(value.toDouble())) {
    return std::nullopt;
  }
  return value.toDouble();
}

// A pick that is one fixed point: a vertex, a sketch point or a
// construction point (Measure's fixedPoint).
bool isPoint(const QJsonObject& item) {
  return item.value(QStringLiteral("kind")).toString() == QStringLiteral("vertex") &&
         item.value(QStringLiteral("point")).isArray();
}

} // namespace

bool measurableInPair(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Face:
  case SelectKind::Vertex:
  case SelectKind::SketchCurve:
  case SelectKind::SketchPoint:
    return true;
  case SelectKind::Edge:
    return !isOpeningEdge(item) || isFreeEdge(item);
  case SelectKind::Plane:
    return !isFixedPlane(item) && !isMountFrame(item);
  case SelectKind::Axis:
    return !isFixedAxis(item);
  case SelectKind::Point:
    return !isFixedPoint(item);
  default:
    return false;
  }
}

QJsonObject pairReference(const SelectionItem& item) {
  QJsonObject reference;
  if (isFreeEdge(item)) {
    reference = freeEdgeReference(item);
  } else if (item.kind == SelectKind::Plane || item.kind == SelectKind::Axis || item.kind == SelectKind::Point) {
    reference.insert(QStringLiteral("datum"), item.owner);
  } else {
    reference = item.reference().toObject();
  }
  if (!item.occurrence.isEmpty()) {
    reference.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  return reference;
}

QString pairHeading(SelectKind a, SelectKind b) {
  const auto pair = [a, b](SelectKind first, SelectKind second) {
    return (a == first && b == second) || (a == second && b == first);
  };
  if (pair(SelectKind::Face, SelectKind::Face)) {
    return QCoreApplication::translate("Selection", "Between faces");
  }
  if (pair(SelectKind::Edge, SelectKind::Edge)) {
    return QCoreApplication::translate("Selection", "Between edges");
  }
  if (pair(SelectKind::Vertex, SelectKind::Vertex)) {
    return QCoreApplication::translate("Selection", "Between vertices");
  }
  if (pair(SelectKind::Edge, SelectKind::Vertex)) {
    return QCoreApplication::translate("Selection", "Between edge and vertex");
  }
  if (pair(SelectKind::Face, SelectKind::Edge)) {
    return QCoreApplication::translate("Selection", "Between face and edge");
  }
  if (pair(SelectKind::Face, SelectKind::Vertex)) {
    return QCoreApplication::translate("Selection", "Between face and vertex");
  }
  if (pair(SelectKind::SketchCurve, SelectKind::SketchCurve)) {
    return QCoreApplication::translate("Selection", "Between sketch curves");
  }
  if (pair(SelectKind::SketchPoint, SelectKind::SketchPoint)) {
    return QCoreApplication::translate("Selection", "Between sketch points");
  }
  if (pair(SelectKind::SketchCurve, SelectKind::SketchPoint)) {
    return QCoreApplication::translate("Selection", "Between sketch curve and point");
  }
  return QCoreApplication::translate("Selection", "Between picks");
}

QStringList pairDirectionRows(const QJsonObject& between, const LengthFormat& format) {
  QStringList rows;
  if (const std::optional<double> angle = number(between, QStringLiteral("angle"))) {
    // As many decimals as Measure's Angle.
    rows << row(QCoreApplication::translate("Selection", "Angle"),
                plainDecimal(qRadiansToDegrees(*angle), 6) + QChar(0x00B0));
  }
  if (const std::optional<double> axes = number(between, QStringLiteral("axis_distance"))) {
    rows << row(QCoreApplication::translate("Selection", "Axis distance"), lengthInUnit(*axes, format));
  }
  if (const std::optional<double> centers = number(between, QStringLiteral("center_distance"))) {
    rows << row(QCoreApplication::translate("Selection", "Center distance"), lengthInUnit(*centers, format));
  }
  return rows;
}

QStringList pairRows(const QJsonObject& answer, const LengthFormat& format) {
  const QJsonObject between = answer.value(QStringLiteral("between")).toObject();
  const std::optional<double> minimum = number(between, QStringLiteral("distance"));
  if (!minimum) {
    return {};
  }
  const QString distance = QCoreApplication::translate("Selection", "Distance");
  const QString closest = QCoreApplication::translate("Selection", "Minimum distance");
  QStringList rows;
  if (const std::optional<double> gap = number(between, QStringLiteral("offset"))) {
    // Parallel planes can overlap outside the picks' bounds: the actual
    // minimum too when it is longer.
    rows << row(distance, lengthInUnit(*gap, format));
    if (std::abs(*minimum - *gap) > 1e-6) {
      rows << row(closest, lengthInUnit(*minimum, format));
    }
  } else {
    const bool points = isPoint(answer.value(QStringLiteral("a")).toObject()) &&
                        isPoint(answer.value(QStringLiteral("b")).toObject());
    rows << row(points ? distance : closest, lengthInUnit(*minimum, format));
  }
  return rows + pairDirectionRows(between, format);
}

} // namespace mitcad
