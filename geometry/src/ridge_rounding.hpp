// SPDX-License-Identifier: MIT
#pragma once

// The end of a thin wedge rounded with a ball too large for the bend its two
// long sides run into (W-379): the roundings of the two sides meet in a ridge
// from where the face is narrower than both reach, and run out at the bend. The
// geometry kernel's fillet has no such construction. With OCCT alone, so that
// it can be tried without the rest of the geometry library.
//
// Where all the face's edges are convex, what a rolling ball leaves of the body
// is what lies inside of every side's own rounded block, so:
//
// - Each side has a block: the material between its wall and the picked face,
//   both run on tangentially past their ends, and its one edge is rounded by the
//   kernel at the radius asked for. Beside the bend the wall ends where it bends
//   tighter than twice the ball.
// - The blocks' common part is the rounded end. The ridge is where two
//   roundings cut each other, also at the face's other corners.
// - It takes the body's place down to a plane under the roundings, not the body
//   cut with the blocks: their walls coincide, which leaves slivers.
// - The bend has no block. A gate, the ruled surface through the two lines where
//   it begins, divides off the nose, which is the body's own material inside of the
//   two long sides' rounded blocks.
// - The parts are joined, and the faces divided by the plane and the gate made one again.

#include <functional>
#include <string>
#include <utility>
#include <vector>

#include <Geom_Surface.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>

namespace mitcad::geometry::detail {

// An edge of the picked face and the face beyond it.
struct RidgeSide {
  TopoDS_Edge edge;
  TopoDS_Face wall;
};

struct RidgeRounding {
  // The rounded body, null where it is not built; `why` then says which step
  // failed.
  TopoDS_Shape shape;
  std::string why;
  // The surface of each rounding's faces, with the index of its side.
  std::vector<std::pair<occ::handle<Geom_Surface>, int>> roundings;
};

// The solid `body` with every edge of its face `face` rounded with a ball of
// `radius`. `sides`: the face's edges in the order of its one outline, all
// convex, as the walls are to each other. Exactly one corner of the outline lies
// in a bend tighter than twice the ball. Every step is checked; the
// result is one closed valid solid that holds a rounding of each side, or
// none. `told` hears of each step. The input is not changed. May throw the
// kernel's exceptions.
RidgeRounding rounded_into_ridge(const TopoDS_Shape& body, const TopoDS_Face& face, const std::vector<RidgeSide>& sides,
                                 double radius, const std::function<void(const std::string&)>& told);

} // namespace mitcad::geometry::detail
