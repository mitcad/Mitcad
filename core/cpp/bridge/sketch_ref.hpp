// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/sketch_ref.rs.

#include <array>
#include <cstddef>
#include <cstdint>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/sketch_ref.h.
struct ModelCurve;
struct IndexedElement;
struct SectionPiece;
struct NamedBoundaryCurve;

rust::Vec<ModelCurve> model_curves(const geometry::Shape& shape, rust::Str name);

rust::Vec<NamedBoundaryCurve> face_boundary(const geometry::Shape& shape, rust::Str face);

// FreeCAD import: a face, edge or vertex by its index ('F', 'E', 'V').
IndexedElement indexed_element(const geometry::Shape& shape, std::uint8_t kind, std::size_t index);

// Every named edge with its curve, by index (mitcad#1656).
rust::Vec<NamedBoundaryCurve> named_edge_curves(const geometry::Shape& shape);

// Section curves of sketches (mitcad#389).
rust::Vec<SectionPiece> section_curves(const geometry::Shape& shape, rust::Str name, std::array<double, 3> origin,
                                       std::array<double, 3> normal);

// Crossing points of a sketch's Intersect (mitcad#736): x0, y0, z0, x1, ...
rust::Vec<double> section_points(const geometry::Shape& shape, rust::Str name, std::array<double, 3> origin,
                                 std::array<double, 3> normal);

// Curves of free edges (mitcad#2395): an opening's, each with its face.
rust::Vec<SectionPiece> opening_curves(const geometry::Shape& shape, std::int32_t index,
                                       rust::Slice<const rust::String> faces, rust::Slice<const double> at);

// The lines and circles that curves run on (mitcad#7442), each curve in order.
rust::Vec<ModelCurve> recognised_curves(rust::Slice<const ModelCurve> curves);

} // namespace mitcad::bridge
