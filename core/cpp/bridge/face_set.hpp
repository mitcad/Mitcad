// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/face_set.rs (mitcad#5629): the edges of
// a set of a body's faces, which the model joins into the set's boundary.

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/face_set.h.
struct FaceSetInfo;

// The faces the names find (every piece of each name), each once, and
// every edge of the body on one of them at least: the faces it lies
// between, its end vertices, its length and whether it lies on the outer
// wire of a face of the set. A name that finds no face is an error.
FaceSetInfo face_set_edges(const geometry::Shape& shape, rust::Slice<const rust::String> faces);

} // namespace mitcad::bridge
