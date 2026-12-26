// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/glued_join.rs (mitcad#3815): copies of
// added material glued onto a body.

#include <memory>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::bridge {

// geometry::glued_join's one piece; null where the glued join is not the
// union of the two.
std::shared_ptr<geometry::Shape> glued_join(const geometry::Shape& body, const geometry::Shape& tool);

} // namespace mitcad::bridge
