// SPDX-License-Identifier: MIT
#include "bridge/solid_offset.hpp"

#include <string>

#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/insertion_prism.hpp"

namespace mitcad::bridge {

std::shared_ptr<geometry::Shape> offset_solid(rust::Str feature, const geometry::Shape& body, double distance) {
  return geometry::offset_solid(std::string(feature), body, distance);
}

std::shared_ptr<geometry::Shape> insertion_prism(rust::Str feature, const geometry::Shape& part,
                                               std::array<double, 3> axis_at, std::array<double, 3> direction,
                                               double travel, bool from_back, bool& axis_covers_silhouette) {
  const auto prism = geometry::insertion_prism(
      std::string(feature), part, gp_Pnt(axis_at[0], axis_at[1], axis_at[2]),
      gp_Vec(direction[0], direction[1], direction[2]), travel, from_back);
  axis_covers_silhouette = prism.axis_covers_silhouette;
  return prism.shape;
}

} // namespace mitcad::bridge
