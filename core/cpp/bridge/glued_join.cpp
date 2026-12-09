// SPDX-License-Identifier: MIT
#include "bridge/glued_join.hpp"

#include <optional>

#include "mitcad/geometry/boolean.hpp"
#include "mitcad_bridge/kernel/glued_join.h"

namespace mitcad::bridge {

std::shared_ptr<geometry::Shape> glued_join(const geometry::Shape& body, const geometry::Shape& tool) {
  const std::optional<geometry::BooleanResult> joined = geometry::glued_join(body, tool);
  if (!joined || joined->pieces.size() != 1) {
    return nullptr;
  }
  return joined->pieces.front().shape;
}

} // namespace mitcad::bridge
