// SPDX-License-Identifier: MIT
#pragma once

// Lines where a body touches itself, held inside a face as internal edges
// that bound other faces too (mitcad#4111): two triangular prisms joined
// onto a block, their shared corner on the block's end face, the walls
// that meet in the corner touching that face along the corner's line
// (face_join.cpp, touching_lines_inside; boolean.cpp keeps such lines
// where two bodies touch). OCCT's fillet and chamfer take an edge of more
// than two faces for no edge they can round ("only 2 faces"), at the
// selected edge or at any edge where a contour passes: the dressups work
// on the body with those lines left out of the faces that hold them (the
// walls then meeting in an edge of their own two faces) and put back what
// is left of them afterwards. Internal to the geometry library.

#include <optional>
#include <string>
#include <vector>

#include <TopoDS_Edge.hxx>

#include "mitcad/geometry/shape.hpp"
#include "vanishing_split.hpp"

namespace mitcad::geometry::detail {

struct TouchingApart {
  // The input with the touching lines left out of the faces that held them
  // as internal edges; the same faces and names otherwise.
  ShapePtr body;
  // Each edge of the input by its index in `body`.
  std::vector<int> edges;
  // The names of `body`'s edges and vertices that differ from the input's
  // (an edge named after the face that held it inside), to the input's.
  UnsplitNames names;
  // The lines left out (edges of `body`), each with the first name of the
  // face that held it.
  struct Line {
    TopoDS_Edge edge;
    std::string face;
  };
  std::vector<Line> lines;
};

// The input apart (TouchingApart) where a face holds an internal edge that
// also bounds another face; none otherwise.
std::optional<TouchingApart> touching_lines_apart(const Shape& input);

// A dressup's result on `apart.body` with the touching lines put back: each
// edge of the result that runs along a line left out and lies on the plane
// face that holds the line's face's name, not being an edge of that face,
// an internal edge of it again. The result itself where none is left or a
// face holding one is not a plane, or the body would not be valid so.
ShapePtr with_touching_lines(const ShapePtr& result, const TouchingApart& apart);

} // namespace mitcad::geometry::detail
