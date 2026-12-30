// SPDX-License-Identifier: MIT
#include "bridge/offset_carried.hpp"

#include <string>
#include <vector>

#include "mitcad/geometry/faceops.hpp"
#include "mitcad_bridge/kernel/offset_carried.h"

namespace mitcad::bridge {

namespace {

std::vector<std::string> names_of(rust::Slice<const rust::String> faces) {
  std::vector<std::string> names;
  for (const rust::String& name : faces) {
    names.emplace_back(name);
  }
  return names;
}

} // namespace

std::shared_ptr<geometry::Shape> offset_faces_carrying_tangent(rust::Str feature, const geometry::Shape& body,
                                                               rust::Slice<const rust::String> faces,
                                                               double distance) {
  return geometry::offset_faces_carrying_tangent(std::string(feature), body, names_of(faces), distance);
}

std::shared_ptr<geometry::Shape> offset_faces_keeping_rounds(rust::Str feature, const geometry::Shape& body,
                                                             rust::Slice<const rust::String> faces, double distance) {
  return geometry::offset_faces_keeping_rounds(std::string(feature), body, names_of(faces), distance);
}

} // namespace mitcad::bridge
