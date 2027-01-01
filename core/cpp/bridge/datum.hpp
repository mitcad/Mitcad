// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/kernel/datum.rs.

#include <cstdint>
#include <memory>

#include "mitcad/geometry/shape.hpp"
#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/kernel/datum.h.
struct DatumVec;
struct DatumSurface;
struct DatumCurve;
struct DatumPointing;
struct DatumFaceEntry;
struct DatumEdgeEntry;
struct DatumVertexEntry;
struct EdgeVertices;
struct DatumBeforeMerge;

DatumSurface datum_face_geometry(const geometry::Shape& shape, rust::Str face);
DatumCurve datum_edge_geometry(const geometry::Shape& shape, rust::Str edge);
DatumVec datum_vertex_point(const geometry::Shape& shape, rust::Str vertex);
// The name now of the vertex the name meant before a join's merge
// (Shape::former_vertex, mitcad#8151); empty for none.
rust::String datum_vertex_before_merge(const geometry::Shape& shape, rust::Str vertex,
                                       rust::Slice<const rust::String> joined);
// The same for an edge and a face (Shape::former_edge, former_face, W-768).
DatumBeforeMerge datum_edge_before_merge(const geometry::Shape& shape, rust::Str edge);
DatumBeforeMerge datum_face_before_merge(const geometry::Shape& shape, rust::Str face);
EdgeVertices datum_edge_vertices(const geometry::Shape& shape, rust::Str edge);
DatumPointing datum_path_point(const geometry::Shape& shape, rust::Slice<const rust::String> edges,
                               std::uint8_t mode, double value, const DatumVec& near);
DatumPointing datum_face_point(const geometry::Shape& shape, rust::Str face, const DatumVec& near);
std::shared_ptr<geometry::Shape> datum_plane_shape(const DatumVec& origin, const DatumVec& normal,
                                                   const DatumVec& x_axis, double size);
std::shared_ptr<geometry::Shape> datum_axis_shape(const DatumVec& origin,
                                                  const DatumVec& direction, double size);
std::shared_ptr<geometry::Shape> datum_point_shape(const DatumVec& point);
rust::Vec<DatumFaceEntry> datum_face_geometries(const geometry::Shape& shape);
rust::Vec<DatumEdgeEntry> datum_edge_geometries(const geometry::Shape& shape);
rust::Vec<DatumSurface> datum_recognised_face_geometries(const geometry::Shape& shape,
                                                         rust::Slice<const std::uint32_t> faces);
rust::Vec<DatumCurve> datum_recognised_edge_geometries(const geometry::Shape& shape,
                                                       rust::Slice<const std::uint32_t> edges);
// Every vertex's name (empty: unnamed) and point (mitcad#2677).
rust::Vec<DatumVertexEntry> datum_vertex_points(const geometry::Shape& shape);

} // namespace mitcad::bridge
