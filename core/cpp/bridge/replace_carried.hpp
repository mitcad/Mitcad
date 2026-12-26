// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/replace_carried.rs (mitcad#4429): Replace
// Face carrying its tangent chain. The tool type is the one the face
// operations' bridge generates.

#include <memory>

#include "bridge/shape.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad_bridge/kernel/faceops.h"
#include "rust/cxx.h"

namespace mitcad::bridge {

// geometry::replace_faces_carrying_tangent.
std::shared_ptr<geometry::Shape> replace_faces_carrying_tangent(rust::Str feature, const geometry::Shape& body,
                                                                rust::Slice<const rust::String> faces,
                                                                const ToolSpec& target,
                                                                const ShapeList& target_shapes);

} // namespace mitcad::bridge
