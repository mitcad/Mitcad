// SPDX-License-Identifier: MIT
#include "bridge/connected_pieces.hpp"

#include <utility>

#include "mitcad/geometry/connected_pieces.hpp"
#include "mitcad_bridge/kernel/connected_pieces.h"

namespace mitcad::bridge {

std::unique_ptr<ShapeList> connected_pieces(const geometry::Shape& shape) {
  auto list = new_shape_list();
  for (auto& piece : geometry::connected_pieces(shape)) {
    list->push(std::move(piece));
  }
  return list;
}

} // namespace mitcad::bridge
