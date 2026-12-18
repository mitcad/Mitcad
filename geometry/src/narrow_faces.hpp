// SPDX-License-Identifier: MIT
#pragma once

// The narrow faces of clean_sliver_faces (sliver_faces.hpp, mitcad#4822)
// for other callers: a face's width as a band, and a body with chosen
// narrow faces taken out, their sides sewn into one edge. The dressups take
// out a jog where a tangent chain breaks (chain_jogs.hpp, mitcad#5169).

#include <optional>
#include <string>

#include <TopoDS_Face.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// The face's width when it is a band no wider than `limit` (mm): every
// point sampled along every edge of its boundary within `limit` of another
// of its edges, and its area at most `limit` times half its perimeter (the
// largest such distance found). None for a face wider somewhere, or with
// fewer than two edges with curves.
std::optional<double> band_width(const TopoDS_Face& face, double limit);

// A new body: `body` without the faces `narrow` (faces of its own), the
// faces around each sewn within `tolerance` (mm), as clean_sliver_faces
// takes its slivers out: the band's two sides become one edge, its ends'
// vertices one vertex, and an edge of a face around it not longer than
// `tolerance` is taken out of that face. The faces of `on_face` (some of
// `narrow`, measured on their own outline, mitcad#5157) first get 3D curves
// along that outline. The faces keep their names, the faces taken out lose
// theirs; `taken` is how many were taken out. The body is not changed.
// Throws when a shell does not close again, `details` after the words.
ShapePtr without_narrow_faces(const Shape& body, const ShapeMap& narrow, const ShapeMap& on_face, double tolerance,
                              int& taken, const std::string& details);

} // namespace mitcad::geometry::detail
