// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi/src/kernel/edge_copies.rs (mitcad#3360): copies of
// a body's edges as free curves, which a Reference Geometry collects into
// one body.

#include <cstddef>
#include <memory>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// geometry::edge_copies with the names as given.
std::shared_ptr<geometry::Shape> edge_copies(const geometry::Shape& shape, rust::Slice<const rust::String> edges);

// geometry::free_curve_count.
std::size_t free_curve_count(const geometry::Shape& shape);

} // namespace mitcad::bridge
