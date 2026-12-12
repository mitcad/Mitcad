// SPDX-License-Identifier: MIT
#include "bridge/replace_carried.hpp"

#include <string>
#include <vector>

#include "bridge/faceops.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad_bridge/kernel/replace_carried.h"

namespace mitcad::bridge {

std::shared_ptr<geometry::Shape> replace_faces_carrying_tangent(rust::Str feature, const geometry::Shape& body,
                                                                rust::Slice<const rust::String> faces,
                                                                const ToolSpec& target,
                                                                const ShapeList& target_shapes) {
  std::vector<std::string> names;
  for (const rust::String& name : faces) {
    names.emplace_back(name);
  }
  return geometry::replace_faces_carrying_tangent(std::string(feature), body, names,
                                                  tool_of(target, target_shapes, nullptr, {}));
}

} // namespace mitcad::bridge
