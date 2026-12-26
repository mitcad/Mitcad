// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/face_rulings.rs (mitcad#4290): sketches on
// general cones and cylinders.

#include <cstdint>
#include <memory>

#include "mitcad/geometry/shape.hpp"
#include "mitcad_bridge/kernel/sweeps.h"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/face_rulings.h.
struct FaceRulingsOutput;

// geometry::face_rulings.
FaceRulingsOutput face_rulings(const geometry::Shape& shape, rust::Str face);

// geometry::face_emboss of the regions as the Rust side lists them; `tops`
// empty, or a tapered region's top curves (mitcad#4312) as many as
// `curves` in the same order.
std::shared_ptr<geometry::Shape> face_emboss(rust::Str feature, const geometry::Shape& body, rust::Str face,
                                             rust::Slice<const rust::String> keys,
                                             rust::Slice<const std::uint32_t> loops,
                                             rust::Slice<const std::uint32_t> sizes,
                                             rust::Slice<const SweepCurve> curves,
                                             rust::Slice<const SweepCurve> tops, double offset);

// geometry::ruled_bands.
std::shared_ptr<geometry::Shape> ruled_bands(rust::Str feature, rust::Slice<const rust::String> names,
                                             rust::Slice<const SweepCurve> from, rust::Slice<const SweepCurve> to);

} // namespace mitcad::bridge
