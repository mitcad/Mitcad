// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/exact_body.rs (mitcad#6787).

#include <memory>

#include "bridge/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/exact_body.h.
struct ExactEdgeData;
struct ExactFaceData;

// The solid the faces enclose (geometry::exact_body).
std::shared_ptr<geometry::Shape> exact_body(rust::Slice<const double> vertices,
                                            rust::Slice<const ExactEdgeData> edges,
                                            rust::Slice<const ExactFaceData> faces, double tolerance);

} // namespace mitcad::bridge
