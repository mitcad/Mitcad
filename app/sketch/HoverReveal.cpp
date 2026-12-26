// SPDX-License-Identifier: MIT
#include "HoverReveal.hpp"

#include <algorithm>
#include <cmath>
#include <initializer_list>

#include "SketchModel.hpp"

namespace mitcad::sketch {

namespace {

// The sketch's origin (a fixed point stored at [0, 0], SketchModel::
// originPoint) or an axis line's far end: points that stand for the
// sketch's frame, not points of the curve that ends there. A relation with
// one of them holds the other side only, so a curve that merely starts at
// the origin does not reveal what other curves have with the origin.
bool standsForFrame(const PointData& p) {
  return !p.axis.isEmpty() || (p.fixed && std::abs(p.at.x) < 1e-9 && std::abs(p.at.y) < 1e-9);
}

} // namespace

QSet<QString> relatedAnnotations(const SketchModel& model, const QString& entity) {
  QSet<QString> related;
  // A fixed point or curve: its Fix symbol, which the overlay picks by the
  // entity's id (none is drawn for the origin point, an axis or projected
  // geometry: nothing to show then).
  const auto point = std::find_if(model.points.begin(), model.points.end(),
                                  [&entity](const PointData& p) { return p.id == entity; });
  const auto curve = std::find_if(model.curves.begin(), model.curves.end(),
                                  [&entity](const CurveData& c) { return c.id == entity; });
  // What the constraints and dimensions are looked up by: the point or
  // curve itself, and for a curve also its own end, center and shoulder
  // (a conic's apex) points (mitcad#4297, GitHub mitcad/Mitcad#1457): a
  // Coincident or Vertical that holds a line's end holds the line. Not a
  // spline's other control or fit points, which would light up most of
  // its neighbourhood, not those points' Fix symbols, and nothing for an
  // axis line, which stands for the sketch's axis.
  QStringList refs{entity};
  if (point != model.points.end()) {
    if (point->fixed) {
      related.insert(entity);
    }
  } else if (curve != model.curves.end()) {
    if (curve->fixed) {
      related.insert(entity);
    }
    if (curve->axis.isEmpty()) {
      for (const QString& own : {curve->start, curve->end, curve->center, curve->apex}) {
        if (own.isEmpty() || refs.contains(own)) {
          continue;
        }
        const auto end = std::find_if(model.points.begin(), model.points.end(),
                                      [&own](const PointData& p) { return p.id == own; });
        if (end != model.points.end() && !standsForFrame(*end)) {
          refs << own;
        }
      }
    }
  } else {
    return related;
  }
  const auto refersTo = [&refs](const QStringList& ids) {
    return std::any_of(refs.begin(), refs.end(), [&ids](const QString& id) { return ids.contains(id); });
  };
  for (const ConstraintData& k : model.constraints) {
    if (refersTo(k.refs)) {
      related.insert(k.id);
    }
  }
  for (const DimensionData& d : model.dimensions) {
    if (refersTo(d.refs)) {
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
  // The four states count up in two bits, constraints the higher one: each
  // step flips the dimensions, and the constraints when the dimensions were
  // on.
  return AnnotationDisplay{!now.dimensions, now.constraints != now.dimensions};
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
