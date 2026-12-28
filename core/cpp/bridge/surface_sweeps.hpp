// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/surface_sweeps.rs. The curve type is the
// one the sweeps bridge generates.

#include <cstddef>
#include <memory>

#include "bridge/shape.hpp"
#include "bridge/sweeps.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad_bridge/kernel/sweeps.h"
#include "rust/cxx.h"

namespace mitcad::bridge {

// geometry::open_faces.
std::shared_ptr<geometry::Shape> open_faces(const geometry::Shape& shape, rust::Str feature,
                                            rust::Slice<const rust::String> roles);
// geometry::extrude_sheet of the chains (`chains[i]` curves each).
std::shared_ptr<geometry::Shape> extrude_sheet(rust::Str feature, rust::Slice<const SweepCurve> curves,
                                               rust::Slice<const std::size_t> chains,
                                               rust::Slice<const double> shift,
                                               rust::Slice<const double> direction, double one, double two);
// geometry::extrude_leaning_sheet (mitcad#6980): both sides' distances and
// tapers, the vector left and right are seen against, and per chain whether
// a positive taper leans to its left.
std::shared_ptr<geometry::Shape> extrude_leaning_sheet(rust::Str feature, rust::Slice<const SweepCurve> curves,
                                                       rust::Slice<const std::size_t> chains,
                                                       rust::Slice<const double> shift,
                                                       rust::Slice<const double> direction,
                                                       rust::Slice<const double> distances,
                                                       rust::Slice<const double> tapers,
                                                       rust::Slice<const double> view,
                                                       rust::Slice<const bool> left);
// geometry::revolve_sheet.
std::shared_ptr<geometry::Shape> revolve_sheet(rust::Str feature, rust::Slice<const SweepCurve> curves,
                                               rust::Slice<const std::size_t> chains,
                                               rust::Slice<const double> origin,
                                               rust::Slice<const double> direction, double angle1,
                                               double angle2);
// geometry::sweep_sheet of the chains with the sweep's options (`input`, the
// guide surfaces' bodies in `bodies`; mitcad#6975), a fixed binormal among
// them (mitcad#6994).
std::shared_ptr<geometry::Shape> sweep_sheet(rust::Str feature, const Frame& frame,
                                             rust::Slice<const SweepCurve> curves,
                                             rust::Slice<const std::size_t> chains, const SweepInput& input,
                                             const ShapeList& bodies);
// geometry::loft_sheet; `merge_tangent`: Tangent Edges Merge (mitcad#2162).
std::shared_ptr<geometry::Shape> loft_sheet(rust::Str feature, rust::Slice<const SweepCurve> curves,
                                            rust::Slice<const std::size_t> chains, bool ruled, bool closed,
                                            bool merge_tangent);
// geometry::helix_sheet (mitcad#1777): the axis as x, y, z, dx, dy, dz;
// the ends (mitcad#1797) as start flat, start transition, end transition,
// end flat.
std::shared_ptr<geometry::Shape> helix_sheet(rust::Str feature, rust::Slice<const SweepCurve> curves,
                                             rust::Slice<const std::size_t> chains, rust::Slice<const double> axis,
                                             double pitch, double revolutions, bool left_handed, double growth,
                                             rust::Slice<const double> ends);

} // namespace mitcad::bridge
