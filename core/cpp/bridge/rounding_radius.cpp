// SPDX-License-Identifier: MIT
#include "bridge/rounding_radius.hpp"

#include <optional>
#include <string>
#include <vector>

#include "mitcad/geometry/rounding_radius.hpp"
#include "mitcad_bridge/kernel/rounding_radius.h"

namespace mitcad::bridge {

RoundingInfo rounding_of(const geometry::Shape& body, rust::Str face) {
  RoundingInfo info{};
  if (const std::optional<geometry::Rounding> rounding = geometry::rounding_of(body, std::string(face))) {
    info.found = true;
    info.radius = rounding->radius;
    info.measured = rounding->measured;
  }
  return info;
}

std::shared_ptr<geometry::Shape> set_rounding_radius(rust::Str feature, const geometry::Shape& body,
                                                     rust::Slice<const rust::String> faces, double radius) {
  std::vector<std::string> names;
  for (const rust::String& name : faces) {
    names.emplace_back(name);
  }
  return geometry::set_rounding_radius(std::string(feature), body, names, radius);
}

} // namespace mitcad::bridge
