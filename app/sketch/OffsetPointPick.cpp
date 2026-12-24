// SPDX-License-Identifier: MIT
#include "OffsetPointPick.hpp"

#include <algorithm>
#include <cmath>

#include "SketchModel.hpp"

namespace mitcad::sketch {

bool madeByDerivedOffset(const SketchModel& model, const QString& id) {
  if (const PointData* p = model.point(id)) {
    return p->derived;
  }
  return std::any_of(model.offsets.begin(), model.offsets.end(),
                     [&id](const OffsetData& o) { return o.derived && o.made.contains(id); });
}

bool takesOffsetPoint(const QString& type, bool offsetPicked) {
  if (type == QStringLiteral("coincident")) {
    return !offsetPicked;
  }
  return type == QStringLiteral("tangent");
}

QString ownPointAt(const SketchModel& model, const QString& point, const QStringList& taken) {
  // A point held on the offset's lies on it to the solver's tolerance; well
  // under what any two points drawn apart have between them (mm).
  constexpr double kSamePlace = 1e-4;
  const PointData* computed = model.point(point);
  if (computed == nullptr) {
    return {};
  }
  QString projected;
  for (const PointData& p : model.points) {
    if (p.derived || !p.axis.isEmpty() ||
        std::hypot(p.at.x - computed->at.x, p.at.y - computed->at.y) > kSamePlace) {
      continue;
    }
    if (taken.contains(p.id)) {
      return {};
    }
    if (!p.reference) {
      return p.id;
    }
    if (projected.isEmpty()) {
      projected = p.id;
    }
  }
  return projected;
}

} // namespace mitcad::sketch
