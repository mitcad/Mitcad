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
#include "mitcad/geometry/surface_offsets.hpp"

namespace mitcad::geometry {

// The edges the names resolve to (each name exactly one edge of the
// shape), each copied with its own curve and vertices where it is in the
// shape, as free edges of one new compound in the order named: no faces,
// and edges that meet in the shape keep ends of their own. Throws, in
// words, for no names, a name that resolves to no edge or to several, and
// a degenerate edge. Copy k carries `curves[k]` as its own name
// (naming.hpp's make_curve_name, mitcad#3441), so that it is named
// "E{<curve>|<curve>}" and later features can pick it; `curves` is empty
// (copies without names) or one name per edge, each different.
ShapePtr edge_copies(const Shape& shape, const std::vector<std::string>& edges,
                     const std::vector<std::string>& curves = {});

// The one free edge of the body that `opening` picks (an edge of its open
// boundary, which has no name; surface_offsets.hpp), copied as edge_copies
// copies a named one: its own curve and vertices where it is in the body,
// the only edge of a new shape without faces, named "E{<curve>|<curve>}".
// What Measure measures of an open edge (mitcad#6374). Throws, in words,
// for an opening the body does not have, and when the opening picks no edge
// or several (one point in `at` picks one).
ShapePtr free_edge_copy(const Shape& body, const OpeningEdges& opening, const std::string& curve);

// How many edges of the shape bound no face (free curves, such as
// edge_copies makes); degenerate edges are not counted.
std::size_t free_curve_count(const Shape& shape);

// The own names of the shape's free curves (edges that bound no face, not
// degenerate) in the shape's edge order (mitcad#3475): the <curve> of each
// one's make_curve_name, empty for a free curve without one (or with two,
// which name none). What a detached Reference Geometry keeps beside its
// B-rep data.
std::vector<std::string> free_curve_names(const Shape& shape);

// A new shape of the same B-rep, its faces and other edge names as they
// are, whose free curve k (in free_curve_names' order) carries `curves[k]`
// as its own name, none for an empty name (mitcad#3475: a detached
// Reference Geometry read back from its kept B-rep data, whose curves have
// lost their names). Throws, in words, when the names are not one per
// free curve or two of them are the same. The shape is left as it is.
ShapePtr with_free_curve_names(const Shape& shape, const std::vector<std::string>& curves);

} // namespace mitcad::geometry
