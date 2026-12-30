// SPDX-License-Identifier: MIT
#pragma once

// The narrow faces of clean_sliver_faces (sliver_faces.hpp, mitcad#4822)
// for other callers: a face's width as a band, and a body with chosen
// narrow faces taken out, their sides sewn into one edge. The dressups take
// out a jog where a tangent chain breaks (chain_jogs.hpp, mitcad#5169).

#include <optional>
#include <string>
#include <vector>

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
// Without `short_edges_out` the sewing keeps its own minimum tolerance and
// takes no edge out of a face for being no longer than `tolerance`: for
// narrow faces whose ends may be longer than `tolerance`, which the faces
// around are sewn along (Fillet's narrow faces beside the selected edges,
// mitcad#5696: a piece of three edges at most 0.0065 wide whose end, shared
// with a third face, is 0.015 long; with the minimum tolerance the sewing
// left the piece cut off the sewn side and the third face's own edge, both
// that long between the same two vertices, apart, and the shell open).
ShapePtr without_narrow_faces(const Shape& body, const ShapeMap& narrow, const ShapeMap& on_face, double tolerance,
                              int& taken, const std::string& details, bool short_edges_out = true);

// `result` (a body made from one without_narrow_faces gave, by an operation
// that leaves the sewn edges it does not touch as they were) with the
// narrow faces `pieces` (faces of the body before the sewing, with their
// names) put back where it left their sewn edges (mitcad#5696). The sewing
// makes each piece's sides one edge, but the faces round it keep their own
// boundaries: where the piece was, the body is closed only within that
// edge's tolerance, and a volume integrated over its faces misses the
// piece's share (two pieces at most 0.0065 wide, 0.0115 mm2 together, took
// 0.096 mm3 off a body of 74176; no face round them comes nearer than 0.006
// to the other side, so none can take a piece in). Each edge of the result
// whose two sides (its curves on its two faces) both lie on a piece and
// apart is made two again, each face's own side between the edge's
// vertices, with a face on the piece's surface between them, named as the
// piece. A new body with the result's names and notes; `result` itself
// where no edge lies across a piece or the new body is not one valid closed
// solid.
ShapePtr with_taken_pieces_filled(const ShapePtr& result, const std::vector<Shape::NamedFace>& pieces);

} // namespace mitcad::geometry::detail
