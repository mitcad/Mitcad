// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/query.rs.

#include <array>
#include <cstddef>
#include <cstdint>
#include <memory>

#include "bridge/shape.hpp"
#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/query.h.
struct FaceInfo;
struct EdgeInfo;
struct MassProperties;
struct VertexMean;
struct SecondMoments;
struct BoundingBox;

rust::Vec<FaceInfo> faces(const geometry::Shape& shape);
rust::Vec<EdgeInfo> edges(const geometry::Shape& shape);
MassProperties mass_properties(const geometry::Shape& shape);
MassProperties fixed_point_properties(const geometry::Shape& shape);
double signed_volume_about(const geometry::Shape& shape, std::array<double, 3> at);
SecondMoments second_moments(const geometry::Shape& shape);
VertexMean vertex_mean(const geometry::Shape& shape);
BoundingBox bounding_box(const geometry::Shape& shape);
// Of the shape placed by the map, `linear` row-major (mitcad#8051).
BoundingBox placed_bounding_box(const geometry::Shape& shape, std::array<double, 9> linear,
                                std::array<double, 3> translation);
BoundingBox enclosing_box(const geometry::Shape& shape);
std::size_t count_edges(const geometry::Shape& shape, rust::Str name);
std::size_t count_faces(const geometry::Shape& shape, rust::Str name);
std::unique_ptr<ShapeList> solids(const geometry::Shape& shape);
std::size_t solid_count(const geometry::Shape& shape);
rust::Vec<BoundingBox> face_bounding_boxes(const geometry::Shape& shape, rust::Slice<const std::uint32_t> faces);
rust::Vec<BoundingBox> edge_bounding_boxes(const geometry::Shape& shape, rust::Slice<const std::uint32_t> edges);
rust::Vec<BoundingBox> bounding_boxes(const ShapeList& shapes);
// The faces' names alone, in face order: no surface, no area (mitcad#5754).
rust::Vec<FaceInfo> face_name_lists(const geometry::Shape& shape);

} // namespace mitcad::bridge
