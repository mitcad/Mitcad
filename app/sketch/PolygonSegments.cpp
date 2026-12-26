// SPDX-License-Identifier: MIT
// The control polygon segments of Control Point Splines (mitcad#4706): the
// span from a control point to the next, named `c7:p3-p4`, for the
// constraint tools' picks and the sketch snaps (mitcad#6573). Only the
// sketch model's data: the app's unit tests take this file alone.
#include "SketchModel.hpp"

#include <algorithm>

#include "SymbolFilter.hpp"

namespace mitcad::sketch {

QString SketchModel::segmentId(const QString& curve, const QString& a, const QString& b) {
  return QStringLiteral("%1:%2-%3").arg(curve, a, b);
}

std::vector<SketchModel::SegmentPick> SketchModel::segmentsOf(const CurveData& c) const {
  std::vector<SegmentPick> out;
  if (c.type != QStringLiteral("spline")) {
    return out;
  }
  for (int i = 0; i + 1 < c.points.size(); ++i) {
    const PointData* a = point(c.points[i]);
    const PointData* b = point(c.points[i + 1]);
    if (a == nullptr || b == nullptr || a->id == b->id) {
      continue;
    }
    out.push_back({c.id, a->id, b->id, a->at, b->at});
  }
  return out;
}

std::vector<SketchModel::SegmentPick> SketchModel::editableSegments(const CurveData& c) const {
  // The type first: asked for every curve at each move of the pointer.
  if (c.type != QStringLiteral("spline") || c.reference || projectedEntity(*this, c.id)) {
    return {};
  }
  std::vector<SegmentPick> out = segmentsOf(c);
  const auto computed = [this](const SegmentPick& s) {
    const PointData* a = point(s.a);
    const PointData* b = point(s.b);
    return a == nullptr || b == nullptr || a->derived || b->derived;
  };
  out.erase(std::remove_if(out.begin(), out.end(), computed), out.end());
  return out;
}

std::optional<SketchModel::SegmentPick> SketchModel::segment(const QString& id) const {
  const int colon = static_cast<int>(id.indexOf(QLatin1Char(':')));
  if (colon <= 0) {
    return std::nullopt;
  }
  const QStringList span = id.mid(colon + 1).split(QLatin1Char('-'));
  if (span.size() != 2) {
    return std::nullopt;
  }
  const CurveData* c = curve(id.left(colon));
  if (c == nullptr) {
    return std::nullopt;
  }
  for (const SegmentPick& s : segmentsOf(*c)) {
    if (s.a == span[0] && s.b == span[1]) {
      return s;
    }
  }
  return std::nullopt;
}

} // namespace mitcad::sketch
