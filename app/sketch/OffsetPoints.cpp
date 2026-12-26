// SPDX-License-Identifier: MIT
// The sketch's own point where an offset computes one (mitcad#6424).
#include "OffsetPoints.hpp"

#include <utility>

#include <QJsonObject>
#include <QJsonValue>

namespace mitcad::sketch {

namespace {

// Two points at one place, in mm: a held point is solved onto the exact
// offset and the offset's own point put there after the solve.
constexpr double kSamePlace = 1e-4;

} // namespace

QString ownPointAt(const SketchModel& model, const QString& point) {
  const PointData* computed = model.point(point);
  if (computed == nullptr || !computed->derived) {
    return {};
  }
  QString onCurve;
  for (const ConstraintData& k : model.constraints) {
    if (!k.active || k.type != QStringLiteral("coincident")) {
      continue;
    }
    QString held = k.json.value(QStringLiteral("point")).toString();
    QString on = k.json.value(QStringLiteral("entity")).toString();
    if (held == point) {
      std::swap(held, on); // the computed point named first
    }
    const PointData* own = model.point(held);
    if (own == nullptr || own->derived || dist(own->at, computed->at) > kSamePlace) {
      continue;
    }
    if (on == point) {
      return own->id;
    }
    const CurveData* curve = onCurve.isEmpty() ? model.curve(on) : nullptr;
    if (curve != nullptr && (curve->start == point || curve->end == point)) {
      onCurve = own->id;
    }
  }
  return onCurve;
}

Selection withOwnPoints(const SketchModel& model, const QString& sketch, const Selection& selection) {
  Selection out;
  for (const SelectionItem& item : selection) {
    const QString own = item.kind == SelectKind::SketchPoint && item.owner == sketch
                            ? ownPointAt(model, item.name)
                            : QString();
    if (own.isEmpty()) {
      out.append(item);
      continue;
    }
    SelectionItem held = item;
    held.name = own;
    if (!selection.contains(held) && !out.contains(held)) {
      out.append(held);
    }
  }
  return out;
}

QStringList coincidentPicks(const SketchModel& model, QStringList picks) {
  if (picks.size() != 2) {
    return picks;
  }
  const QStringList given = picks;
  for (int i = 0; i < 2; ++i) {
    const PointData* other = model.point(given[1 - i]);
    if (other != nullptr && !other->derived) {
      continue; // held on the computed point
    }
    if (const QString own = ownPointAt(model, given[i]); !own.isEmpty()) {
      picks[i] = own;
    }
  }
  return picks;
}

} // namespace mitcad::sketch
