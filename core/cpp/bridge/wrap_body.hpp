// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/wrap_body.rs (mitcad#5024): bodies bent
// round an axis parallel to a neutral plane.

#include <memory>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// geometry::wrap_body; `origin`, `along` and `away` three numbers each;
// `full_turn` a body that goes once round (mitcad#5420).
std::shared_ptr<geometry::Shape> wrap_body(const geometry::Shape& body, rust::Slice<const double> origin,
                                           rust::Slice<const double> along, rust::Slice<const double> away,
                                           double radius, bool full_turn);

// geometry::wrap_extent of the same axis and plane: the least s, t and h,
// then the greatest ones, six numbers.
rust::Vec<double> wrap_extent(const geometry::Shape& body, rust::Slice<const double> origin,
                              rust::Slice<const double> along, rust::Slice<const double> away, double radius);

} // namespace mitcad::bridge
