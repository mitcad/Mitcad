// SPDX-License-Identifier: MIT
#include "SymbolHover.hpp"

#include <algorithm>
#include <initializer_list>
#include <utility>

#include <QJsonObject>
#include <QJsonValue>

#include "SketchModel.hpp"

namespace mitcad::sketch {

namespace {

// Looked up in the model's lists themselves (not its id indexes, which
// only SketchModel::load builds), so that the unit test's models need no
// load.
const PointData* pointOf(const SketchModel& model, const QString& id) {
  const auto found =
      std::find_if(model.points.begin(), model.points.end(), [&id](const PointData& p) { return p.id == id; });
  return found == model.points.end() ? nullptr : &*found;
}

const CurveData* curveOf(const SketchModel& model, const QString& id) {
  const auto found =
      std::find_if(model.curves.begin(), model.curves.end(), [&id](const CurveData& c) { return c.id == id; });
  return found == model.curves.end() ? nullptr : &*found;
}

// The spline of a control polygon segment's name ("c7:p3-p4",
// mitcad#4706), empty for any other text.
QString segmentSpline(const QString& text) {
  const QStringList parts = text.split(QLatin1Char(':'));
  if (parts.size() != 2 || parts.at(1).split(QLatin1Char('-')).size() != 2) {
    return {};
  }
  return parts.at(0);
}

} // namespace

QStringList symbolParticipants(const SketchModel& model, const QString& annotation) {
  QStringList out;
  if (annotation.isEmpty()) {
    return out;
  }
  const auto add = [&model, &out](const QString& id) {
    if (!id.isEmpty() && !out.contains(id) && (pointOf(model, id) != nullptr || curveOf(model, id) != nullptr)) {
      out << id;
    }
  };
  // A joint's Coincident symbol (mitcad#5551): the point the curves share
  // and the curves that meet there.
  if (const QString shared = jointPoint(annotation); !shared.isEmpty()) {
    const auto joint = std::find_if(model.joints.begin(), model.joints.end(),
                                    [&shared](const JointData& j) { return j.id == shared; });
    if (joint != model.joints.end()) {
      add(joint->id);
      for (const QString& curve : joint->curves) {
        add(curve);
      }
    }
    return out;
  }
  // A constraint: what it holds, as the model lists it (an equal spacing's
  // anchors, not its direction line). A control polygon segment
  // (mitcad#4706) names its spline and its two control points: the
  // segment's own cue stands for it, so only the two points are added, the
  // spline only where another field of the constraint names it.
  const auto constraint = std::find_if(model.constraints.begin(), model.constraints.end(),
                                       [&annotation](const ConstraintData& k) { return k.id == annotation; });
  if (constraint != model.constraints.end()) {
    QStringList refs = constraint->refs;
    for (const char* field : {"segment", "to"}) {
      const QString spline = segmentSpline(constraint->json.value(QLatin1String(field)).toString());
      if (!spline.isEmpty()) {
        refs.removeOne(spline);
      }
    }
    for (const QString& ref : std::as_const(refs)) {
      add(ref);
    }
    return out;
  }
  // A fixed point's or curve's Fix symbol, which the overlay picks by the
  // entity's id: the entity itself.
  const PointData* point = pointOf(model, annotation);
  const CurveData* curve = curveOf(model, annotation);
  if ((point != nullptr && point->fixed) || (curve != nullptr && curve->fixed)) {
    out << annotation;
  }
  return out;
}

QStringList tangentPairCurves(const SketchModel& model, const ConstraintData& constraint) {
  if (constraint.type != QStringLiteral("tangent") || constraint.refs.size() != 2 ||
      !constraint.json.value(QStringLiteral("at")).toString().isEmpty()) {
    return {};
  }
  const QString& a = constraint.refs.at(0);
  const QString& b = constraint.refs.at(1);
  if (a == b || curveOf(model, a) == nullptr || curveOf(model, b) == nullptr) {
    return {};
  }
  return QStringList{a, b};
}

QStringList symbolPlaces(const ConstraintData& constraint) {
  if (constraint.type != QStringLiteral("horizontal_points") && constraint.type != QStringLiteral("vertical_points")) {
    return constraint.refs;
  }
  const auto isTip = [](const QString& id) {
    return id.endsWith(QStringLiteral(":after")) || id.endsWith(QStringLiteral(":before"));
  };
  const QString a = constraint.json.value(QStringLiteral("a")).toString();
  const QString b = constraint.json.value(QStringLiteral("b")).toString();
  return isTip(a) || isTip(b) ? QStringList{a, b} : constraint.refs;
}

} // namespace mitcad::sketch
