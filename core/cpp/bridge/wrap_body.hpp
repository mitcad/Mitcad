// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi/src/kernel/wrap_body.rs (mitcad#5024): bodies bent
// round an axis parallel to a neutral plane.

#include <memory>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// geometry::wrap_body; `origin`, `along` and `away` three numbers each.
std::shared_ptr<geometry::Shape> wrap_body(const geometry::Shape& body, rust::Slice<const double> origin,
                                           rust::Slice<const double> along, rust::Slice<const double> away,
                                           double radius);

} // namespace mitcad::bridge
