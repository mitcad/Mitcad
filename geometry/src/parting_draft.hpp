// SPDX-License-Identifier: MIT
#pragma once

// Draft from a parting line (mitcad#4618): faces drafted from edges of the
// body, curved and non-planar ones too. Each drafted face is replaced by the
// ruled surface through its parting edges that makes the draft angle
// with the pull direction, trimmed by its neighbours as Replace Face trims
// (replace_by_slab). Internal to the geometry library; faceops.cpp's draft
// calls it for a DraftSpec with parting edges.

#include <optional>
#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pln.hxx>

#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// A face a parting-line draft drafts and its parting edges (indices into
// the body).
struct PartingFace {
  int face = -1;
  std::vector<int> edges;
  // In a two-sided draft (`spec.angle2`, mitcad#4819): the face lies on the
  // parting line's other side and is drafted by the second angle against
  // the pull direction.
  bool other = false;
};

// The faces a draft from the parting line `spec.parting_edges` drafts, with
// their parting edges, pulled along `pull`. With `spec.faces` given, those
// faces, each of which must border the parting line; else, at each edge of
// the parting line, the face on its pull side, or with `spec.other_side`
// the face on the other side. Tangent Chain carries the parting line on
// along the edges that continue it smoothly end to end; with the faces
// given (mitcad#4819), at such an edge the face on the side the faces at
// the edge it continues lie on is drafted too (a given face there is). Two-
// sided (`spec.angle2`, mitcad#4819): the faces on both sides, each marked
// with its side; faces not given, both faces at each edge; given, each
// face on the side it lies on, and an edge may then have a given face on
// each side. Throws in words where an edge is unknown, lies between no two
// faces, has no face on the drafted side, or a given face does not border
// the line, lies on neither side of it or on both.
std::vector<PartingFace> parting_faces(const Shape& body, const DraftSpec& spec, const gp_Dir& pull);

// Where every drafted face is planar and its parting edges are straight and
// on one line: each face's neutral plane, the plane through that line whose
// normal is the pull direction's part across it (as a draft about fixed
// edges turns its faces, fixed_edge_planes), in the faces' order. Null
// otherwise, and where a drafted face meets the face beyond one of its
// parting edges smoothly (a split face's pieces, mitcad#4819), which the
// kernel's draft would carry the draft on into.
std::optional<std::vector<gp_Pln>> straight_parting_planes(const Shape& body, const std::vector<PartingFace>& faces,
                                                           const gp_Dir& pull);

// The faces drafted by `angle` from their parting edges: the parting line's
// edges in smooth chains, each chain's faces replaced by the surface through
// the chain that makes `angle` with `pull` (a positive angle leans
// the surface into the material along the pull direction, so it removes
// material on the pull side of the parting line and adds on the other),
// trimmed by the faces around. The drafted faces keep their names (pieces
// "#k"); faces of one chain that become one face hold all their names.
// Throws in words where a face turns a corner of the parting line, runs
// square to the pull direction there, or the parting line runs too close to
// the pull direction for the angle. The surfaces are built on `body`; with
// `onto` (a two-sided draft's other side, mitcad#4819) the faces are
// replaced on it, found by their names, instead of on `body`.
ShapePtr parting_draft_by_surfaces(const std::string& feature, const Shape& body,
                                   const std::vector<PartingFace>& faces, const gp_Dir& pull, double angle,
                                   const ShapePtr& onto = nullptr);

} // namespace mitcad::geometry::detail
