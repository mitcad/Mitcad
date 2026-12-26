// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/surface_offsets.rs.

#include <array>
#include <cstdint>
#include <memory>

#include "bridge/shape.hpp"
#include "mitcad/geometry/shape.hpp"
// Extend up to curves (mitcad#3666).
#include "mitcad_bridge/kernel/sweeps.h"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/surface_offsets.h.
struct RuledData;
struct OpeningData;

// geometry::offset_surface.
std::shared_ptr<geometry::Shape> offset_surface(rust::Str feature, const geometry::Shape& body,
                                                rust::Slice<const rust::String> faces, double distance,
                                                bool chain);
// geometry::ruled_surface.
std::shared_ptr<geometry::Shape> ruled_surface(rust::Str feature, const geometry::Shape& body,
                                               const RuledData& spec);
// geometry::extend_surface.
std::shared_ptr<geometry::Shape> extend_surface(const geometry::Shape& body, rust::Slice<const rust::String> edges,
                                                rust::Slice<const OpeningData> openings, double distance,
                                                std::uint8_t mode);

// geometry::extend_surface_to (mitcad#3666): up to curves, up to the named
// faces of a body (all when none), up to a plane.
std::shared_ptr<geometry::Shape> extend_surface_to_curves(const geometry::Shape& body,
                                                          rust::Slice<const rust::String> edges,
                                                          rust::Slice<const OpeningData> openings,
                                                          rust::Slice<const SweepCurve> curves, std::uint8_t mode);
std::shared_ptr<geometry::Shape> extend_surface_to_faces(const geometry::Shape& body,
                                                         rust::Slice<const rust::String> edges,
                                                         rust::Slice<const OpeningData> openings,
                                                         const geometry::Shape& target,
                                                         rust::Slice<const rust::String> faces, std::uint8_t mode);
std::shared_ptr<geometry::Shape> extend_surface_to_plane(const geometry::Shape& body,
                                                         rust::Slice<const rust::String> edges,
                                                         rust::Slice<const OpeningData> openings,
                                                         std::array<double, 3> origin, std::array<double, 3> normal,
                                                         std::uint8_t mode);

} // namespace mitcad::bridge
