// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/flatten.rs (mitcad#6260): faces of a body
// laid flat as one net.

#include <memory>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/flatten.h.
struct FlattenedNet;

// geometry::flatten_faces; `seam` three numbers, or none.
FlattenedNet flatten_faces(rust::Str feature, const geometry::Shape& body, rust::Slice<const rust::String> faces,
                           rust::Slice<const rust::String> cut_edges, rust::Slice<const double> seam, bool on_xy);

} // namespace mitcad::bridge
