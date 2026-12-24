// SPDX-License-Identifier: MIT
#include "bridge/flat_union.hpp"

#include <vector>

#include "mitcad_bridge/kernel/flat_union.h"

namespace mitcad::bridge {

std::shared_ptr<geometry::Shape> unite_flat_layer(const ShapeList& shapes, double z0, double z1) {
  std::vector<const geometry::Shape*> raw;
  for (const auto& shape : shapes.items()) {
    raw.push_back(shape.get());
  }
  return geometry::unite_flat_layer(raw, z0, z1);
}

} // namespace mitcad::bridge
