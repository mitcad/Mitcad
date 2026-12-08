// SPDX-License-Identifier: MIT
#include "mitcad/geometry/piece_order.hpp"

#include <cstddef>
#include <stdexcept>
#include <vector>

#include <TopoDS_Shape.hxx>

#include "util.hpp"

namespace mitcad::geometry {

std::vector<int> face_piece_order(const Shape& shape, const std::vector<int>& faces) {
  return detail::run("piece order", [&] {
    const int count = shape.face_count();
    std::vector<TopoDS_Shape> pieces;
    pieces.reserve(faces.size());
    for (const int i : faces) {
      if (i < 0 || i >= count) {
        throw std::out_of_range("piece order: an index lies outside the shape's faces");
      }
      pieces.push_back(shape.face(i));
    }
    std::vector<int> order;
    order.reserve(pieces.size());
    for (const std::size_t k : detail::piece_order(pieces)) {
      order.push_back(static_cast<int>(k));
    }
    return order;
  });
}

} // namespace mitcad::geometry
