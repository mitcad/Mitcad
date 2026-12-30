// SPDX-License-Identifier: MIT
#pragma once

#include <array>
#include <optional>

#include <Bnd_Box.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Trsf.hxx>
#include <gp_XYZ.hxx>

#include "render/Renderer.hpp"

namespace mitcad::render {

// The triangles of a shape's faces (their display triangulation; faces
// without one are meshed first), as a renderer's mesh in the shape's own
// coordinates: each face keeps its vertices, with normals averaged over its
// own triangles, and the faces come in the order the application's shapes
// number them (MeshData::faceTriangles). Every triangle faces out of the
// solid whatever way the triangulation winds (mitcad#319): by the outward
// normals of the face's surface, and a closed mesh body by its volume
// (MeshData::turned counts those turned round). A mesh body's texture
// coordinates (its triangulation's UV nodes, mitcad#1862) come with it
// (MeshData::uvs). Reads the shape's
// triangulations, so like drawing it, only while no job computes the model.
//
// With `middle`, a shape far from its own coordinates' origin (farOrigin,
// view/FarOrigin.hpp) is meshed about its middle, given there: the vertices
// are in single precision, whose steps are 2 m at 26 000 km (mitcad#7853).
// `middle` is zero for any other shape; placementOf puts the mesh back.
MeshData meshOf(const TopoDS_Shape& shape, gp_XYZ* middle = nullptr);

// BodyData::transform of a mesh made about `middle`, of a body at `placement`.
std::array<double, 12> placementOf(const gp_Trsf& placement, const gp_XYZ& middle);

// The box of a mesh's vertices; none without any.
std::optional<ViewBounds> meshBox(const MeshData& mesh);
// Adds that box placed by `transform` (BodyData::transform) to `box`.
void addPlaced(Bnd_Box& box, const ViewBounds& mesh, const std::array<double, 12>& transform);

} // namespace mitcad::render
