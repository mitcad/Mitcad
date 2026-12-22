// SPDX-License-Identifier: MIT
#pragma once

#include <array>
#include <cstddef>
#include <vector>

#include <TopoDS_Shape.hxx>
#include <V3d_TypeOfOrientation.hxx>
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
};

struct CubeBodyMesh {
  std::vector<CubeBodyTriangle> triangles;
  bool empty() const { return triangles.empty(); }
  // How many of the 26 targets have triangles.
  int targetCount() const;
  // The triangles of one target.
  std::size_t trianglesOf(V3d_TypeOfOrientation target) const;
};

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
CubeBodyMesh cubeBodyMesh(const TopoDS_Shape& shape);

// The same from triangles already in the design's coordinates (corners
// counter-clockwise seen from outside); cubeBodyMesh's second half, for
// tests.
CubeBodyMesh cubeBodyMeshOf(const std::vector<std::array<gp_XYZ, 3>>& triangles);

} // namespace mitcad
