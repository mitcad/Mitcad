// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/dressup.rs.

#include <cstdint>
#include <memory>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/dressup.h.
struct FilletSet;
struct ChamferSet;
struct CornerSetback;
enum class ChamferCornerKind : std::uint8_t;

// `contact_line_rides` (mitcad#5622): the fillet built inside a
// geometry::ContactLineRidesScope; `imported` (mitcad#5974): inside a
// geometry::ImporterFilletScope too.
std::shared_ptr<geometry::Shape> fillet(rust::Str feature, const geometry::Shape& body,
                                        rust::Slice<const FilletSet> sets, bool rolling_ball_corners,
                                        rust::Slice<const CornerSetback> setbacks, bool contact_line_rides,
                                        bool imported);
std::shared_ptr<geometry::Shape> chamfer(rust::Str feature, const geometry::Shape& body,
                                         rust::Slice<const ChamferSet> sets, ChamferCornerKind corner,
                                         rust::Slice<const CornerSetback> setbacks);
// The corners a fillet or chamfer sets back with their worked-out
// setbacks (mitcad#3952).
rust::Vec<CornerSetback> fillet_setback_corners(const geometry::Shape& body, rust::Slice<const FilletSet> sets,
                                                bool rolling_ball_corners);
rust::Vec<CornerSetback> chamfer_setback_corners(const geometry::Shape& body, rust::Slice<const ChamferSet> sets,
                                                 ChamferCornerKind corner);

rust::Vec<rust::String> shape_notes(const geometry::Shape& shape);
rust::Vec<rust::String> shape_infos(const geometry::Shape& shape);
// The places of each note as a JSON array (mitcad#1327).
rust::Vec<rust::String> shape_note_places(const geometry::Shape& shape);
// Its remarks and the places of each as a JSON array (mitcad#1914).
rust::Vec<rust::String> shape_remarks(const geometry::Shape& shape);
rust::Vec<rust::String> shape_remark_places(const geometry::Shape& shape);

// chamfer(), keeping the strips its exact size leaves (mitcad#5849).
std::shared_ptr<geometry::Shape> chamfer_keeping_strips(rust::Str feature, const geometry::Shape& body,
                                                        rust::Slice<const ChamferSet> sets, ChamferCornerKind corner,
                                                        rust::Slice<const CornerSetback> setbacks, double kept_strip);

} // namespace mitcad::bridge
