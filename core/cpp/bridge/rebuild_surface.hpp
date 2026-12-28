// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/rebuild_surface.rs (mitcad#6976):
// B-spline faces of a surface body fitted again within a tolerance.

#include <cstdint>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/rebuild_surface.h.
struct RebuiltBody;

// geometry::rebuild_surface; `degree` 0 for the automatic way.
RebuiltBody rebuild_surface(const geometry::Shape& body, rust::Slice<const rust::String> faces, double tolerance,
                            std::int32_t degree, std::int32_t spans_u, std::int32_t spans_v, std::uint8_t continuity);

} // namespace mitcad::bridge
