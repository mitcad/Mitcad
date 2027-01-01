// SPDX-License-Identifier: MIT
#pragma once

// The pieces of faces split by a tool or along curves, as a named shape
// (mitcad#1853, mitcad#8103). Internal to the geometry library.

#include <vector>

#include <BRepBuilderAPI_MakeShape.hxx>
#include <TopoDS_Shape.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// The shape a split of the body's faces `chosen` made, checked, its faces
// named after the body's through the splitter's history, the pieces of each
// split face numbered "#k". `split` is the splitter's result (or the one
// shape its compound holds) and `cuts` the edges the tool cut the faces
// along, as they lie in the result or on it.
//
// A region that crosses the seam of its face (a cylinder's or a cone's side)
// is one face: the splitter leaves a piece on either side of the seam, and
// they are joined before the pieces are numbered. Every other edge stays, a
// cut along the seam too, and so does the seam where the pieces beside it
// also meet in a cut (one line along a cylinder, which divides the side only
// together with the seam). The body and the split are not changed.
ShapePtr named_split(const TopoDS_Shape& split, BRepBuilderAPI_MakeShape& splitter, const Shape& body,
                     const std::vector<int>& chosen, const TopoDS_Shape& cuts);

} // namespace mitcad::geometry::detail
