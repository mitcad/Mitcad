// SPDX-License-Identifier: MIT
// Straight curve features as lines, points and sketch circles for frames
// (mitcad#5478); see FramePicks.hpp.
#include "FramePicks.hpp"

#include <initializer_list>

#include <QJsonObject>
#include <QLatin1String>
#include <QObject>

namespace mitcad::cmd {
namespace {

bool geometryIs(const SelectionItem& item, std::initializer_list<const char*> kinds) {
  for (const char* kind : kinds) {
    if (item.geometry == QLatin1String(kind)) {
      return true;
    }
  }
  return false;
}

bool isPoint(const SelectionItem& item) {
  return item.kind == SelectKind::Point || item.kind == SelectKind::Vertex || item.kind == SelectKind::SketchPoint;
}

bool isRound(const SelectionItem& item) { return geometryIs(item, {"circle", "arc"}); }

} // namespace

bool isLineInputItem(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Axis:
    return true;
  case SelectKind::Edge:
  case SelectKind::SketchCurve:
    return geometryIs(item, {"line"});
  case SelectKind::Feature:
    return isFeatureCurve(item);
  default:
    return false;
  }
}

bool isFrameDirection(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Axis:
  case SelectKind::Plane:
  case SelectKind::Point:
  case SelectKind::Vertex:
  case SelectKind::SketchPoint:
    return true;
  case SelectKind::Edge:
  case SelectKind::SketchCurve:
    return geometryIs(item, {"line"}) || isRound(item);
  case SelectKind::Face:
    return geometryIs(item, {"plane", "cylinder", "cone", "torus"});
  case SelectKind::Feature:
    return isFeatureCurve(item);
  default:
    return false;
  }
}

bool isFrameOrigin(const SelectionItem& item) {
  if (item.kind == SelectKind::Edge || item.kind == SelectKind::SketchCurve) {
    return isRound(item);
  }
  return isPoint(item);
}

QString notACurveFeature(const SelectionItem& item) {
  return item.kind == SelectKind::Feature && !isFeatureCurve(item)
             ? QObject::tr("This feature makes no curve: pick a curve feature's curve, or geometry in the view.")
             : QString();
}

std::optional<SelectionItem> curveFeatureItemOf(const QJsonValue& reference) {
  const QJsonObject o = reference.toObject();
  const QString feature = o.value(QStringLiteral("feature")).toString();
  if (o.size() != 1 || feature.isEmpty()) {
    return std::nullopt;
  }
  return featureCurveItem(feature);
}

} // namespace mitcad::cmd
