// SPDX-License-Identifier: MIT
#include "HoverReveal.hpp"

#include <algorithm>

#include "SketchModel.hpp"

namespace mitcad::sketch {

QSet<QString> relatedAnnotations(const SketchModel& model, const QString& entity) {
  QSet<QString> related;
  // A fixed point or curve: its Fix symbol, which the overlay picks by the
  // entity's id (none is drawn for the origin point, an axis or projected
  // geometry: nothing to show then).
  const auto point = std::find_if(model.points.begin(), model.points.end(),
                                  [&entity](const PointData& p) { return p.id == entity; });
  const auto curve = std::find_if(model.curves.begin(), model.curves.end(),
                                  [&entity](const CurveData& c) { return c.id == entity; });
  if (point != model.points.end()) {
    if (point->fixed) {
      related.insert(entity);
    }
  } else if (curve != model.curves.end()) {
    if (curve->fixed) {
      related.insert(entity);
    }
  } else {
    return related;
  }
  for (const ConstraintData& k : model.constraints) {
    if (k.refs.contains(entity)) {
      related.insert(k.id);
    }
  }
  for (const DimensionData& d : model.dimensions) {
    if (d.refs.contains(entity)) {
      related.insert(d.id);
    }
  }
  return related;
}

QStringList relatedConstraintIds(const SketchModel& model, const QString& entity, const QSet<QString>& related) {
  QStringList ids;
  if (related.contains(entity)) {
    ids << QStringLiteral("fix");
  }
  for (const ConstraintData& k : model.constraints) {
    if (related.contains(k.id)) {
      ids << k.id;
    }
  }
  return ids;
}

QStringList relatedDimensionIds(const SketchModel& model, const QSet<QString>& related) {
  QStringList ids;
  for (const DimensionData& d : model.dimensions) {
    if (related.contains(d.id)) {
      ids << d.id;
    }
  }
  return ids;
}

AnnotationDisplay toggledAnnotations(const AnnotationDisplay& now) {
  const bool show = !now.dimensions || !now.constraints;
  return AnnotationDisplay{show, show};
}

} // namespace mitcad::sketch
