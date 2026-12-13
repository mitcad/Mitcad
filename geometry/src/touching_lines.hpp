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

// Whether a dressup of `edges` (indices of the input's edges) meets a
// touching line (mitcad#4363): one of the edges, or of the geometry
// kernel's contours laid out from them along the edges they run on into,
// ends where a line does or has a face that holds one (the dressup changes
// that face), or the kernel meets an edge of more than two faces there (it
// refuses those with "only 2 faces" before it builds anything). With
// MITCAD_DRESSUP_TRACE a "dressup-trace:" line says what it decided.
// Elsewhere the dressup works on the body as it is: taken apart, a body
// whose touching line bounds two faces of one surface (a slot's end
// touching a rounded corner's band from inside, the band split there) had
// them joined into one face after the dressup, far from its edges, and
// the line was lost with it.
bool contours_meet_touching_lines(const Shape& input, const std::vector<int>& edges);

// A dressup's result on `apart.body` with the touching lines put back: each
// edge of the result that runs along a line left out and lies on the plane
// face that holds the line's face's name, not being an edge of that face,
// an internal edge of it again. The result itself where none is left or a
// face holding one is not a plane, or the body would not be valid so.
ShapePtr with_touching_lines(const ShapePtr& result, const TouchingApart& apart);

} // namespace mitcad::geometry::detail
