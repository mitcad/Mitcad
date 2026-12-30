// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/form.rs (mitcad#1757).

#include <memory>

#include "bridge/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/form.h.
struct FormPatch;

// The patches as faces sewn within `tolerance`, with `closed` one solid
// (geometry::patch_body); `flat_as_planes`: a flat patch a face of its plane
// (mitcad#7254).
std::shared_ptr<geometry::Shape> patch_body(rust::Slice<const FormPatch> patches, bool closed, double tolerance,
                                            bool flat_as_planes);

} // namespace mitcad::bridge
