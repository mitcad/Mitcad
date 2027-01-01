// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/rounding_radius.rs (mitcad#8202): the
// radius of a rounding read and set.

#include <memory>

#include "bridge/shape.hpp"
#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/rounding_radius.h.
struct RoundingInfo;

// geometry::rounding_of.
RoundingInfo rounding_of(const geometry::Shape& body, rust::Str face);

// geometry::set_rounding_radius.
std::shared_ptr<geometry::Shape> set_rounding_radius(rust::Str feature, const geometry::Shape& body,
                                                     rust::Slice<const rust::String> faces, double radius);

} // namespace mitcad::bridge
