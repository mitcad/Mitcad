// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/geometry_check.rs (mitcad#3113): what is
// wrong with a body's B-rep for Check Geometry.

#include "bridge/shape.hpp"
#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/geometry_check.h.
struct GeometryCheckParams;
struct GeometryCheckInfo;
struct GapPlacement;
struct BodyGapsInfo;

// geometry::check_geometry of the shape within the limits, its findings'
// faces, edges and vertices by name (a face by its first name).
GeometryCheckInfo check_geometry(const geometry::Shape& shape, const GeometryCheckParams& params);

// geometry::check_gaps_between of the shapes, each placed by its placement
// (mitcad#3307), each gap's edges by name or by their openings.
BodyGapsInfo check_gaps_between(const ShapeList& shapes, rust::Slice<const GapPlacement> places,
                                const GeometryCheckParams& params);

} // namespace mitcad::bridge
