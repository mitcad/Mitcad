// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi/src/kernel/solid_offset.rs (mitcad#2928): a solid
// grown by a distance on every side, as a Combine cut's clearance grows
// its tools.

#include <memory>

#include "bridge/shape.hpp"
#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// geometry::offset_solid: the solid `body` grown by `distance` mm on every
// side, with sharp edges; the faces keep their names.
std::shared_ptr<geometry::Shape> offset_solid(rust::Str feature, const geometry::Shape& body, double distance);

} // namespace mitcad::bridge
