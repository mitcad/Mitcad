// SPDX-License-Identifier: MIT
#pragma once

// Faces on a sphere that hold one of its poles or a piece of its seam,
// rebuilt on the same sphere parameterized about another axis (mitcad#4498).
//
// A sphere made by revolving an arc that ends on the axis has its pole in
// the face and its seam running down from the pole. Cut by planes beside
// the axis (a revolved dome cut to a slab and split), the face keeps the
// pole and the piece of the seam between the pole and a cut edge: the cut
// edge is split where the seam ends on it, and the seam is an edge inside
// the face. The geometry kernel's offset of the body has to move that
// piece of the seam and the pole with the face and trim them where the
// offset neighbours cut the offset sphere. The same face on the sphere
// with its axis turned has neither: its pole and seam lie off the face,
// and its boundary is its cut edges only.

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// A copy of `body` whose faces on a sphere that hold a pole or a seam edge
// and lie within less than half of the sphere are rebuilt on the same
// sphere with its axis turned so that its poles and seam lie off the face
// by at least a twentieth of the radius: the same faces, exactly, without
// the seam and pole edges, with the cut edge the seam ended on joined
// again where it was split there; the faces in the same order with their
// names, the shape's notes kept. Null where no face is such, or a face or
// the body does not rebuild valid with the same area.
ShapePtr spheres_turned_off_poles(const Shape& body);

} // namespace mitcad::geometry::detail
