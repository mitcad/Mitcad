// SPDX-License-Identifier: MIT
// Parts of no length the exact hidden-line removal leaves on round edges
// (mitcad#6790).

#include "hlr_short_parts.hpp"

#include <algorithm>
#include <cstddef>
#include <vector>

#include <GeomAbs_CurveType.hxx>
#include <HLRAlgo_EdgeStatus.hxx>
#include <HLRBRep_Algo.hxx>
#include <HLRBRep_Curve.hxx>
#include <HLRBRep_Data.hxx>
#include <HLRBRep_EdgeData.hxx>

namespace mitcad::geometry::detail {

bool join_short_parts(HLRAlgo_EdgeStatus& status, double shortest) {
  if (status.AllVisible() || status.AllHidden()) {
    return false;
  }
  double start = 0.0;
  double end = 0.0;
  float start_tolerance = 0.0F;
  float end_tolerance = 0.0F;
  status.Bounds(start, start_tolerance, end, end_tolerance);
  struct Part {
    double from;
    double to;
  };
  std::vector<Part> seen;
  bool changed = false;
  // How far the first and the last part may lie from the edge's ends and
  // still reach them, as HLRAlgo_EdgeIterator takes it.
  double at_start = shortest;
  double at_end = shortest;
  const int count = status.NbVisiblePart();
  for (int k = 1; k <= count; ++k) {
    Part part{0.0, 0.0};
    float from_tolerance = 0.0F;
    float to_tolerance = 0.0F;
    status.VisiblePart(k, part.from, from_tolerance, part.to, to_tolerance);
    if (!(part.to - part.from > shortest)) {
      changed = true;
      continue;
    }
    if (seen.empty()) {
      at_start = std::max(shortest, static_cast<double>(start_tolerance) + static_cast<double>(from_tolerance));
    }
    at_end = std::max(shortest, static_cast<double>(end_tolerance) + static_cast<double>(to_tolerance));
    if (!seen.empty() && part.from - seen.back().to <= shortest) {
      seen.back().to = std::max(seen.back().to, part.to);
      changed = true;
      continue;
    }
    seen.push_back(part);
  }
  if (!seen.empty()) {
    // A hidden part of no length at an end of the edge.
    if (seen.front().from > start && seen.front().from - start <= shortest) {
      changed = true;
    }
    if (seen.back().to < end && end - seen.back().to <= shortest) {
      changed = true;
    }
  }
  if (!changed) {
    return false;
  }
  if (seen.empty()) {
    status.HideAll();
    return true;
  }
  // The whole edge seen, then what lies between the seen parts hidden again.
  status.Initialize(start, start_tolerance, end, end_tolerance);
  if (seen.front().from - start > at_start) {
    status.Hide(start, 0.0F, seen.front().from, 0.0F, false, false);
  }
  for (std::size_t k = 0; k + 1 < seen.size(); ++k) {
    status.Hide(seen[k].to, 0.0F, seen[k + 1].from, 0.0F, false, false);
  }
  if (end - seen.back().to > at_end) {
    status.Hide(seen.back().to, 0.0F, end, 0.0F, false, false);
  }
  return true;
}

int join_short_parts(const HLRBRep_Algo& algo) {
  const occ::handle<HLRBRep_Data> data = algo.DataStructure();
  if (data.IsNull()) {
    return 0;
  }
  int changed = 0;
  for (int e = 1; e <= data->NbEdges(); ++e) {
    HLRBRep_EdgeData& edge = data->EDataArray().ChangeValue(e);
    if (edge.Vertical()) {
      continue;
    }
    const HLRBRep_Curve& curve = edge.Geometry();
    const GeomAbs_CurveType type = curve.GetType();
    // (A line's or another open curve's part of no length stays one.)
    if (type != GeomAbs_Circle && type != GeomAbs_Ellipse && !curve.IsPeriodic()) {
      continue;
    }
    HLRAlgo_EdgeStatus& status = edge.Status();
    double start = 0.0;
    double end = 0.0;
    float start_tolerance = 0.0F;
    float end_tolerance = 0.0F;
    status.Bounds(start, start_tolerance, end, end_tolerance);
    if (!(end - start > kShortestPart)) {
      edge.Selected(false);
      ++changed;
    } else if (join_short_parts(status)) {
      ++changed;
    }
  }
  return changed;
}

} // namespace mitcad::geometry::detail
