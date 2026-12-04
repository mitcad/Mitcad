// SPDX-License-Identifier: MIT
#include "bridge/edge_copies.hpp"

#include <string>
#include <vector>

#include "mitcad/geometry/edge_copies.hpp"
#include "mitcad_bridge/kernel/edge_copies.h"

namespace mitcad::bridge {

std::shared_ptr<geometry::Shape> edge_copies(const geometry::Shape& shape, rust::Slice<const rust::String> edges) {
  std::vector<std::string> names;
  names.reserve(edges.size());
  for (const rust::String& name : edges) {
    names.emplace_back(name.data(), name.size());
  }
  return geometry::edge_copies(shape, names);
}

std::size_t free_curve_count(const geometry::Shape& shape) { return geometry::free_curve_count(shape); }

} // namespace mitcad::bridge
