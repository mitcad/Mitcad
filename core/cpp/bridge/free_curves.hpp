// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/free_curves.rs (mitcad#3540): curves of
// given geometry as one shape of free edges, a sketch written to IGES.

#include <memory>

#include "mitcad/geometry/shape.hpp"
#include "mitcad_bridge/kernel/sweeps.h"
#include "rust/cxx.h"

namespace mitcad::bridge {

// geometry::free_curves of the curves, each as a path curve.
std::shared_ptr<geometry::Shape> free_curves(rust::Slice<const SweepCurve> curves);

} // namespace mitcad::bridge
