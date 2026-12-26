// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/connected_pieces.rs (mitcad#3208): the
// separate pieces of a body, which Split Body's Separate Pieces keeps some
// of.

#include <memory>

#include "bridge/shape.hpp"
#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// geometry::connected_pieces: each solid and each group of faces outside
// solids joined through shared edges, with their face names, in geometric
// order.
std::unique_ptr<ShapeList> connected_pieces(const geometry::Shape& shape);

} // namespace mitcad::bridge
