// SPDX-License-Identifier: MIT
#include "bridge/solid_offset.hpp"

#include <string>

#include "mitcad/geometry/faceops.hpp"

namespace mitcad::bridge {

std::shared_ptr<geometry::Shape> offset_solid(rust::Str feature, const geometry::Shape& body, double distance) {
  return geometry::offset_solid(std::string(feature), body, distance);
}

} // namespace mitcad::bridge
