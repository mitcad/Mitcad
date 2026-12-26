// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/edge_copies.rs (mitcad#3360): copies of
// a body's edges as free curves, which a Reference Geometry collects into
// one body.

#include <cstddef>
#include <cstdint>
#include <memory>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// geometry::edge_copies with the names as given.
std::shared_ptr<geometry::Shape> edge_copies(const geometry::Shape& shape, rust::Slice<const rust::String> edges,
                                             rust::Slice<const rust::String> curves);

// geometry::free_curve_count.
std::size_t free_curve_count(const geometry::Shape& shape);

// geometry::free_curve_names (mitcad#3475).
rust::Vec<rust::String> free_curve_names(const geometry::Shape& shape);

// geometry::with_free_curve_names with the names as given (mitcad#3475).
std::shared_ptr<geometry::Shape> with_free_curve_names(const geometry::Shape& shape,
                                                       rust::Slice<const rust::String> curves);

// geometry::free_edge_copy of the opening at `index`, of the edges along
// `faces` (none: all), nearest the points `at` (x, y, z of each), named
// `curve` (mitcad#6374).
std::shared_ptr<geometry::Shape> free_edge_copy(const geometry::Shape& body, std::int32_t index,
                                                rust::Slice<const rust::String> faces, rust::Slice<const double> at,
                                                rust::Str curve);

} // namespace mitcad::bridge
