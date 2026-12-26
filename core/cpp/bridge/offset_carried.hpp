// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/offset_carried.rs (mitcad#4531): Offset
// Face carrying its tangent chain.

#include <memory>

#include "bridge/shape.hpp"
#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// geometry::offset_faces_carrying_tangent.
std::shared_ptr<geometry::Shape> offset_faces_carrying_tangent(rust::Str feature, const geometry::Shape& body,
                                                               rust::Slice<const rust::String> faces,
                                                               double distance);

} // namespace mitcad::bridge
