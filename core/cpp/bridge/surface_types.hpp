// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/surface_types.rs (mitcad#5960): each
// face's surface type for Surface Type Analysis.

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated
// mitcad_bridge/kernel/surface_types.h.
struct FaceSurfaceTypeInfo;

// geometry::face_surface_types of every face, in the shape's face order:
// the stored type's word and, for a spline face on an analytic surface,
// that surface's word (empty otherwise).
rust::Vec<FaceSurfaceTypeInfo> face_surface_types(const geometry::Shape& shape);

} // namespace mitcad::bridge
