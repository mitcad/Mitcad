// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/piece_order.rs (mitcad#3751): the order
// in which the kernel numbers the pieces of a split face.

#include <cstdint>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// geometry::face_piece_order of the faces at these indices: their positions
// in `faces`, in the order the pieces that share a name are numbered.
rust::Vec<std::uint32_t> face_piece_order(const geometry::Shape& shape, rust::Slice<const std::uint32_t> faces);

} // namespace mitcad::bridge
