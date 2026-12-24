// SPDX-License-Identifier: MIT
#pragma once

#include <array>
#include <cstddef>
#include <map>
#include <vector>

#include <QColor>

#include <TopoDS_Shape.hxx>
#include <V3d_TypeOfOrientation.hxx>
#include <gp_Trsf.hxx>
#include <gp_XYZ.hxx>

namespace mitcad {

// A body of the open design that stands for the orientation cube
// (mitcad#5825, View › the cube's menu › Use Body as Orientation Cube…):
// its triangles, each given the camera direction of the cube's 26 faces,
// edges and corners nearest to the direction from the body's middle to the
// triangle, so that the cube's hover, clicks and turns work on the body as
// on the cube's own parts.
struct CubeBodyTriangle {
  // Its corners, the body's middle (the middle of its triangles' extent)
  // at the origin and the farthest corner of all at distance 1, in the
  // design's axes: the cube scales it to the sphere inside its box, so
  // that it fits the cube's place whichever way the view turns, without
  // distortion.
  std::array<gp_XYZ, 3> corners;
  // Its unit normal, outwards (by the face's orientation).
  gp_XYZ normal;
  // The face, edge or corner of the cube it stands for.
  V3d_TypeOfOrientation target = V3d_Xpos;
  // The body's face it is part of (mitcad#6379), by geometry::Shape's face
  // index (TopExp::MapShapes' order from 0, as BodyDisplay::FaceLook names
  // faces), the pieces cut at a region's border included; -1: not known.
  int face = -1;
};

// The colours the body is drawn in (mitcad#6379): its appearance's, and
// those of the faces with appearances of their own, by face index. An
// invalid colour is the default look (the cube's bevel grey).
struct CubeBodyColors {
  QColor body;
  std::map<int, QColor> faces;
  // The colour of one face (the body's when it has none of its own).
  const QColor& of(int face) const;
  bool operator==(const CubeBodyColors& other) const { return body == other.body && faces == other.faces; }
  bool operator!=(const CubeBodyColors& other) const { return !(*this == other); }
};

struct CubeBodyMesh {
  std::vector<CubeBodyTriangle> triangles;
  bool empty() const { return triangles.empty(); }
  // How many of the 26 targets have triangles.
  int targetCount() const;
  // The triangles of one target.
  std::size_t trianglesOf(V3d_TypeOfOrientation target) const;
  // How far the triangles reach from the middle along the design's X, Y
  // and Z (mitcad#5886): half the extent of the fitted body in each axis.
  gp_XYZ halfExtent() const;
};

// The triangles drawn in one colour, by index into CubeBodyMesh::triangles.
struct CubeBodyColorGroup {
  QColor color; // invalid: the default look
  std::vector<std::size_t> triangles;
};

// A body's triangles by the colour each is drawn in (mitcad#6379), a group
// for each distinct colour that has triangles, in the order they first
// appear.
std::vector<CubeBodyColorGroup> cubeBodyColorGroups(const CubeBodyMesh& mesh, const CubeBodyColors& colors);

// The unit direction of one of the cube's 26 parts (V3d_Xpos … V3d_XnegYnegZneg),
// from the cube's middle towards it: (1, 0, 0) for V3d_Xpos, (1, -1, 0) / √2
// for V3d_XposYneg and so on.
gp_XYZ cubeTargetDirection(V3d_TypeOfOrientation target);

// The part whose direction is nearest to `direction` (the largest cosine;
// the first in V3d_TypeOfOrientation's order on a tie). A null direction
// gives V3d_Xpos.
V3d_TypeOfOrientation nearestCubeTarget(const gp_XYZ& direction);

// The body's triangles for the cube: a copy of the shape meshed coarsely
// (the shape itself, its faces' meshes included, is not changed), faces
// without a surface (a mesh body) by the triangles they carry, centred and
// scaled as CubeBodyTriangle says, and each triangle cut into smaller ones
// where it crosses from one target's region into another's, so that the
// regions follow the directions from the middle to within about a
// hundredth of the body's size. Empty for a shape without faces or
// triangles (the caller then keeps the standard cube).
//
// `placement` is where the body's occurrence places it in the design
// (mitcad#5886): a body of a moved or turned component, which the shape
// gives in its component's own coordinates, is turned by it into the
// design's axes, so that its regions lie as the standard cube's do. Only
// its turn counts: the body is centred and fitted anyway, so the
// placement's translation changes nothing.
//
// Each triangle names the shape's face it comes from (mitcad#6379).
CubeBodyMesh cubeBodyMesh(const TopoDS_Shape& shape, const gp_Trsf& placement = gp_Trsf());

// The same from triangles in the shape's coordinates (corners
// counter-clockwise seen from outside), turned by `placement` as above;
// cubeBodyMesh's second half, for tests. `faces` holds each triangle's face
// (CubeBodyTriangle::face), or is empty where none is known.
CubeBodyMesh cubeBodyMeshOf(const std::vector<std::array<gp_XYZ, 3>>& triangles,
                            const gp_Trsf& placement = gp_Trsf(), const std::vector<int>& faces = {});

// Whether two placements turn a body the same way (their translations
// aside): the same body mesh for both (OcctViewer::setCubeBody meshes it
// again only when the turn changes).
bool sameCubeBodyTurn(const gp_Trsf& a, const gp_Trsf& b);

} // namespace mitcad
