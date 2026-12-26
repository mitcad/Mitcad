// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/vertex_chamfer.rs (mitcad#3943): corners
// of a solid cut off by the triangle through points on their three edges.

#include <memory>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/vertex_chamfer.h.
struct VertexChamferCorner;

// geometry::vertex_chamfer on `body`.
std::shared_ptr<geometry::Shape> vertex_chamfer(rust::Str feature, const geometry::Shape& body,
                                                rust::Slice<const VertexChamferCorner> corners);

} // namespace mitcad::bridge
