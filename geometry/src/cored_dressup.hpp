// SPDX-License-Identifier: MIT
#pragma once

// Fillets whose rounded corners meet with none of an edge left between them
// (mitcad#1954): a cube of 10 rounded by 5 on every edge, a block of
// 10 x 10 x 20 rounded so, a stepped block rounded by half its width.
//
// OCCT's fillet cannot build them: the corner patches at both ends of such
// an edge meet on a spine of no length. Where the body is a prism of planar
// faces (two parallel ends, every other face a plane along the direction
// between them, reaching from end to end), the fillet's result is the set of
// points within r of the body's core, the section's polygon with every side
// the fillet rounds moved inward by r, between the ends moved inward by r:
// a rounding is the ball rolled along the core's edge. The core's corners
// are mitred (the moved sides meet where their lines cross), as the
// kernel's roundings of two edges that meet at an inner (concave) corner of
// a face end on each other's surfaces; a side the fillet leaves alone (no
// rounded edge on it) is moved outward instead, so that the result runs on
// past it and is cut by it; one the section reaches past (concave in the
// section, mitcad#4129) stays where it is, nothing swept past it, so that
// the result ends on it as the body does. A rounded side whose edges on
// the ends are not rounded (flat, mitcad#4129) is treated as one left
// alone, and the roundings of its rounded corners are cut out along the
// whole prism and past its ends (the section's corner outside the circle
// of r tangent to both sides): they run straight to the end faces and meet
// the roundings along the ends in a mitre, as two roundings of one radius
// meet at a vertex whose third edge is sharp. Where the fillet rounds the
// edge of an inner corner between two rounded sides too (mitcad#2068), the
// ball rolls between
// those sides' roundings: the core's inner corner is closed by a disc of 2r
// (the core's arc about the centres of the balls that touch both roundings),
// so that the inner edge's rounding is the ball swept along that arc. Where
// the ends lie exactly 2r apart, the core is flat; where the polygon's sides
// meet in a point or a segment, it is a point (the ball) or a segment (a
// capsule).
//
// Built here as the union of the core's pieces swept by the ball: the core
// polygon thickened by r (where it has an area), each core edge's half
// stadium (the ball's section about it, on its outer side) swept along it
// (turned about the arc's centre along an arc), and at each outer corner of
// the core the same section turned about the corner by the angle the core
// turns there; then cut by the faces the fillet leaves alone.

#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

struct CoredFillet {
  // The body rounded, its roundings named <feature>:fillet(<edge>) and its
  // corners <feature>:corner(<vertex>) (a face that several edges' or
  // corners' roundings became, the core's corner or edge they all meet in,
  // holds all their names), the faces left of the body's keeping theirs.
  // Null when the body or the selection is not such (see below).
  ShapePtr shape;
  // Selected inner (concave) edges between two rounded faces, where the
  // shape is null: the core's corner closed by the disc of 2r did not build
  // (no disc touches both core edges beside the corner or their far ends,
  // or the arc meets the rest of the core at an inner corner).
  std::vector<int> inner;
};

// The body's selected edges (`radius` per edge of the body, above 0 for
// those selected) rounded so. Null unless: one solid of planar faces, a
// prism along a selected straight edge's direction with its ends at least
// 2r apart and one loop of edges on each end; every selected edge of one
// radius r; the faces with no selected edge (left alone) are sides of the
// prism; a rounded side has both its edges on the ends selected or neither
// (then the whole section lies on its inner side); every outer edge
// between two faces that have selected edges is selected (an inner one may
// be: its corner closed as above); the moved sides' lines meet in the
// polygon's order, no side turned round, and every outer corner of the
// core is r or more from every rounded side; a flat side's corners'
// roundings touch both sides within them and leave some of the flat side
// between them; the result is one valid solid (within the body where a
// side is flat or concave).
CoredFillet cored_fillet(const std::string& feature, const Shape& body, const std::vector<double>& radius);

} // namespace mitcad::geometry::detail
