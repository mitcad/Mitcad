// SPDX-License-Identifier: MIT
// The pick list of sketch editing (mitcad#2957, GitHub mitcad/Mitcad#966):
// which of the edited sketch's curves a press held still lists, and which
// of them read as projected. The list itself, its words, its hover and its
// choice are sketch mode's (SketchController.cpp, view/PickList).
// Only the sketch model's data: the app's unit tests take this file alone.
#include "SketchPickList.hpp"

#include <algorithm>
#include <utility>
#include <vector>

#include "SketchModel.hpp"

namespace mitcad::sketch {

QStringList curvesUnder(const SketchModel& model, const V2& at, double pixel, double reach,
                        const std::function<bool(const CurveData&)>& eligible) {
  std::vector<std::pair<double, QString>> near;
  if (!(pixel > 0.0)) {
    return {};
  }
  for (const CurveData& curve : model.curves) {
    // An axis's line is drawn across the view: the press's own hit test
    // leaves it out too.
    if (!curve.axis.isEmpty() || curve.id.isEmpty()) {
      continue;
    }
    const double pixels = curve.curve.distanceTo(at) / pixel;
    if (!(pixels <= reach)) {
      continue;
    }
    if (eligible && !eligible(curve)) {
      continue;
    }
    // Each curve once.
    const bool listed = std::any_of(near.cbegin(), near.cend(),
                                    [&curve](const auto& entry) { return entry.second == curve.id; });
    if (!listed) {
      near.emplace_back(pixels, curve.id);
    }
  }
  // Nearest first; the sketch's order among equal ones.
  std::stable_sort(near.begin(), near.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
  QStringList ids;
  ids.reserve(static_cast<qsizetype>(near.size()));
  for (const auto& entry : near) {
    ids << entry.second;
  }
  return ids;
}

bool pickListOffered(const QStringList& curves) { return curves.size() >= 2; }

bool projectedCurve(const SketchModel& model, const CurveData& curve) {
  if (curve.reference) {
    return true;
  }
  return std::any_of(model.projections.cbegin(), model.projections.cend(),
                     [&curve](const ProjectionData& p) { return p.entities.contains(curve.id); });
}

} // namespace mitcad::sketch
