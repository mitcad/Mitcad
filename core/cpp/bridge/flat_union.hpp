// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/flat_union.rs (mitcad#5994): flat layers
// united in their plane (mitcad/geometry/flat_union.hpp).

#include <memory>

#include "bridge/shape.hpp"
#include "mitcad/geometry/flat_union.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// geometry::unite_flat_layer of the shapes between z = z0 and z = z1.
std::shared_ptr<geometry::Shape> unite_flat_layer(const ShapeList& shapes, double z0, double z1);

} // namespace mitcad::bridge
