// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/profile_offset.rs (mitcad#3211): sketch
// regions offset in their plane for a solid Extrude or Revolve. The profile
// types are the ones the profile bridge generates.

#include "mitcad_bridge/kernel/profile.h"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/profile_offset.h.
struct OffsetRegion;

// geometry::offset_regions: each region offset by `distance` (positive
// grows it), the segments named as the source segments they come from.
rust::Vec<OffsetRegion> offset_profile_regions(const Frame& frame, rust::Slice<const Region> regions,
                                               double distance);

} // namespace mitcad::bridge
