// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/face_revolve.rs (mitcad#539).

#include <memory>

#include "bridge/shape.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad_bridge/kernel/profile_feature.h"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/face_revolve.h.
struct FaceRevolution;

// geometry::revolve_face; up to its target when it has one (mitcad#5751),
// the target's body indexing `bodies`.
std::shared_ptr<geometry::Shape> revolve_face(rust::Str feature, const geometry::Shape& body, rust::Str face,
                                              rust::Str key, const FaceRevolution& revolution,
                                              const TargetInput& target, const ShapeList& bodies);

} // namespace mitcad::bridge
