// SPDX-License-Identifier: MIT
#pragma once

// The faces an operation changed between a body and a piece of its result,
// and the volume between the two, measured on what changed alone
// (mitcad#8037). Internal to the geometry library.

#include <cstddef>
#include <vector>

#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>

namespace mitcad::geometry::detail {

struct FaceChange {
  // The piece's faces that are not the body's, and the body's that are not
  // the piece's, each as its shape uses it.
  std::vector<TopoDS_Face> added;
  std::vector<TopoDS_Face> lost;
  // For each face of the piece the place among the body's faces of the one
  // it is, -1 for an added one (both in TopExp_Explorer's order).
  std::vector<int> kept;
  // The body's distinct faces, and whether it uses one of them twice (by two
  // shells): that one is listed once, and its second use in the piece counts
  // as added.
  std::size_t body_faces = 0;
  bool repeated = false;
};

// `body` is the copy an operation worked on, whose faces the piece shares
// where the operation kept them. A face turned over is another face.
FaceChange face_change(const TopoDS_Shape& body, const TopoDS_Shape& piece);

// The volume the piece has more than the body (negative: less), in one
// integral over the added faces and the lost ones reversed: together they
// bound what changed. A plane face that only lost or got some of its outlines
// is measured on those alone: an outline that a lost and an added face on one
// plane share gives both the same integral, which cancels (a plate's top
// with hundreds of holes, one more cut into it, was integrated over every
// hole's edge, before and after).
double volume_added(const FaceChange& change);

} // namespace mitcad::geometry::detail
