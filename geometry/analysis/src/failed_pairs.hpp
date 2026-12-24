// SPDX-License-Identifier: MIT
#pragma once

// The pairs of faces a boolean could not intersect (mitcad#6115).

#include <utility>
#include <vector>

#include <Message_Report.hxx>
#include <Standard_Handle.hxx>
#include <TopoDS_Face.hxx>

namespace mitcad::analysis::detail {

// The pairs of faces whose intersection a boolean's report (its GetReport())
// warns failed, crossing or not. A failed pair with an edge or a vertex is
// not among them.
std::vector<std::pair<TopoDS_Face, TopoDS_Face>> failed_face_pairs(const occ::handle<Message_Report>& report);

// Whether a boolean lost the curve where two faces cross: its report (its
// GetReport()) warns that the intersection of a pair of faces failed, and
// the two may cross each other. OCCT goes on without the pair's curve and
// reports no error, so that the result may lack faces or be empty.
//
// A failed pair that only touches lost nothing and does not count: one face
// lies on one side of the other's plane, reaching it at most, or beside the
// other in that plane, within their tolerances. That is told from the
// faces' boxes in the axes of the plane, each the box of the face's own
// points (trimmed_face_box) and not of its surface beyond its boundary
// (mitcad#6330); a pair without a plane counts, and so does one whose boxes
// overlap although the faces pass each other. Every other warning, a failed
// pair with an edge or a vertex too, does not count.
bool crossing_lost(const occ::handle<Message_Report>& report);

} // namespace mitcad::analysis::detail
