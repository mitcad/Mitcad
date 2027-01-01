// SPDX-License-Identifier: MIT
// Curve on Face's insert between two points (mitcad#4145, mitcad#4183);
// see CurveOnFaceInsert.hpp.
#include "CurveOnFaceInsert.hpp"

#include <algorithm>
#include <limits>

#include <gp_Vec.hxx>

namespace mitcad::cmd {

bool picksFaceOnly(const Selection& chosen, const SelectionItem& item) {
  return std::none_of(chosen.begin(), chosen.end(), [&item](const SelectionItem& face) {
    return face.owner == item.owner && face.occurrence == item.occurrence;
  });
}

std::pair<double, double> alongPolyline(const std::vector<gp_Pnt>& line, const gp_Pnt& p) {
  double nearest = std::numeric_limits<double>::infinity();
  double where = 0.0;
  double run = 0.0;
  for (std::size_t i = 0; i + 1 < line.size(); ++i) {
    const gp_Vec span(line[i], line[i + 1]);
    const double length = span.Magnitude();
    const double t = length > 0.0 ? std::clamp(gp_Vec(line[i], p).Dot(span) / (length * length), 0.0, 1.0) : 0.0;
    const double d = line[i].Translated(span * t).Distance(p);
    if (d < nearest) {
      nearest = d;
      where = run + t * length;
    }
    run += length;
  }
  return {where, nearest};
}

std::optional<std::size_t> fitPointInsertion(const std::vector<gp_Pnt>& curve, const std::vector<gp_Pnt>& points,
                                             const gp_Pnt& at, double reach) {
  if (curve.size() < 2 || points.size() < 2) {
    return std::nullopt;
  }
  const auto [where, gap] = alongPolyline(curve, at);
  if (!(gap <= reach)) {
    return std::nullopt;
  }
  std::size_t index = 0;
  for (const gp_Pnt& point : points) {
    if (alongPolyline(curve, point).first < where) {
      ++index;
    }
  }
  if (index == 0 || index >= points.size()) {
    return std::nullopt;
  }
  return index;
}

} // namespace mitcad::cmd
