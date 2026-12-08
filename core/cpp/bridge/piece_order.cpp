// SPDX-License-Identifier: MIT
#include "bridge/piece_order.hpp"

#include <vector>

#include "mitcad/geometry/piece_order.hpp"
#include "mitcad_bridge/kernel/piece_order.h"

namespace mitcad::bridge {

rust::Vec<std::uint32_t> face_piece_order(const geometry::Shape& shape, rust::Slice<const std::uint32_t> faces) {
  std::vector<int> indices;
  indices.reserve(faces.size());
  for (const std::uint32_t i : faces) {
    indices.push_back(static_cast<int>(i));
  }
  rust::Vec<std::uint32_t> order;
  for (const int k : geometry::face_piece_order(shape, indices)) {
    order.push_back(static_cast<std::uint32_t>(k));
  }
  return order;
}

} // namespace mitcad::bridge
