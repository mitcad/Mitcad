// SPDX-License-Identifier: MIT
#pragma once

// Whether an edge is one point to OCCT: no piece a rounding is walked
// along, however short it is (the dressup's short edges, dressup.cpp's
// short_piece, which make a fillet try OCCT's tighter tolerances).

#include <TopoDS_Edge.hxx>

namespace mitcad::geometry::detail {

// Whether `edge` is one point to OCCT: degenerated; or its two vertices
// overlap within their tolerances (mitcad#4507: a round bar's piece
// 0.000001 long, its ends 0.0000004 apart within vertex tolerances of
// 0.0000005); or it starts and ends at one vertex and is no longer than
// twice that vertex's tolerance, so that every point of it lies within the
// tolerance (mitcad#5650: a closed edge 0.00000575 long at a vertex of
// tolerance 0.00177, where a rounding's piece past a groove's lip meets the
// handle's side). False for an edge without vertices; throws what OCCT
// throws.
bool one_point_edge(const TopoDS_Edge& edge);

} // namespace mitcad::geometry::detail
