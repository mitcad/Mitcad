// SPDX-License-Identifier: MIT
#pragma once

// Copies of a body's edges as free curves (mitcad#3360): the curves a
// Reference Geometry collects beside whole bodies and copied faces into
// one body, a compound that is never sewn or fused. Read only: the body is
// not modified.

#include <cstddef>
#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// The edges the names resolve to (each name exactly one edge of the
// shape), each copied with its own curve and vertices where it is in the
// shape, as free edges of one new compound in the order named: no faces,
// and edges that meet in the shape keep ends of their own. Throws, in
// words, for no names, a name that resolves to no edge or to several, and
// a degenerate edge.
ShapePtr edge_copies(const Shape& shape, const std::vector<std::string>& edges);

// How many edges of the shape bound no face (free curves, such as
// edge_copies makes); degenerate edges are not counted.
std::size_t free_curve_count(const Shape& shape);

} // namespace mitcad::geometry
