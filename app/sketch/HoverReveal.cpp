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

bool StepReveal::followSelection(const QStringList& selectedConstraints) {
  bool changed = false;
  // A deselection or a deletion: what left the selection is not kept.
  for (qsizetype i = selected.size() - 1; i >= 0; --i) {
    if (!selectedConstraints.contains(selected.at(i))) {
      selected.removeAt(i);
      changed = true;
    }
  }
  // Selected while revealed (a click on its step, its row or its symbol).
  if (!hovered.isEmpty() && selectedConstraints.contains(hovered) && !selected.contains(hovered)) {
    selected << hovered;
    changed = true;
  }
  return changed;
}

bool StepReveal::keepOnly(const QSet<QString>& constraints) {
  bool changed = false;
  if (!hovered.isEmpty() && !constraints.contains(hovered)) {
    hovered.clear();
    changed = true;
  }
  for (qsizetype i = selected.size() - 1; i >= 0; --i) {
    if (!constraints.contains(selected.at(i))) {
      selected.removeAt(i);
      changed = true;
    }
  }
  return changed;
}

QString StepReveal::describe() const {
  QStringList parts;
  if (!hovered.isEmpty()) {
    parts << (selected.contains(hovered) ? QStringLiteral("%1 (hover, selection)") : QStringLiteral("%1 (hover)"))
                 .arg(hovered);
  }
  for (const QString& id : selected) {
    if (id != hovered) {
      parts << QStringLiteral("%1 (selection)").arg(id);
    }
  }
  return parts.isEmpty() ? QStringLiteral("none") : parts.join(QStringLiteral(", "));
}

QString stepRevealTarget(const SketchModel& model, const QString& row, const QStringList& stepItems, bool overStep) {
  const auto isConstraint = [&model](const QString& id) {
    return !id.isEmpty() && std::any_of(model.constraints.begin(), model.constraints.end(),
                                        [&id](const ConstraintData& k) { return k.id == id; });
  };
  if (!row.isEmpty()) {
    return isConstraint(row) ? row : QString();
  }
  if (overStep && stepItems.size() == 1 && isConstraint(stepItems.first())) {
    return stepItems.first();
  }
  return {};
}

} // namespace mitcad::sketch
