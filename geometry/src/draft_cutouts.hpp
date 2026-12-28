// SPDX-License-Identifier: MIT
#pragma once

// Drafts that run into cut-outs of the drafted faces' neighbours
// (mitcad#2971). Internal to the geometry library.
//
// The geometry kernel's draft gives each drafted face its new surface and
// trims its neighbours along it, but keeps every face's loops: a draft
// cannot change the body's topology. Where a drafted face tilts into a
// cut-out of a neighbouring face (a hole cut into the top face 3 mm inside
// the rim of a cone whose side is drafted steeper: the side runs into the
// hole, which must break out through it), the neighbour's outer loop then
// crosses the cut-out's loop and the result is not valid. The draft is
// then made on the body with those cut-outs filled (their walls left out,
// the loops they leave in the neighbours closed), where nothing stands in
// the drafted faces' way, and the regions the cut-outs took out of the
// body are cut out of the drafted body again: the drafted faces and the
// cut-outs' walls trim each other, and each cut-out breaks out through the
// drafted faces where they now cross it. The cut-outs are the features
// whose faces meet the rest of the body only along whole inner loops of
// the drafted faces' neighbours, on the material side (a hole, a pocket, a
// groove cut into the face): a protrusion standing on a neighbour is not
// one, and the body is left as it is.

#include <functional>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// Drafts the faces of a body (indices into that body).
using DraftOf = std::function<ShapePtr(const Shape& body, const std::vector<int>& faces)>;

// The draft of `faces` of `body` (made by `draft`) with the cut-outs of the
// neighbours of `drafted` (the faces the draft tilts: the selected ones and
// the tangent ones it takes along) filled for the draft and cut out of its
// result again, as above. The result's faces are named after the draft's
// and, on the cut-outs' walls, after the body's. None when the body is not
// one solid of one shell or the neighbours hold no such cut-out. Throws
// where the draft of the filled body or a boolean fails (the caller then
// reports the draft's own failure).
std::optional<ShapePtr> draft_past_cutouts(const Shape& body, const std::vector<int>& faces,
                                           const std::vector<int>& drafted, const DraftOf& draft);

// Drafts that run into features standing on or cut into the drafted faces'
// body (mitcad#3080). A boss or pad near the rim of the face the drafted
// side meets hangs over the side once an inward draft has tilted the side
// under it; a hole or notch at the rim, or one cutting into the drafted
// side, breaks out through the tilted side. The kernel's draft keeps every
// face's loops, so it leaves such a body invalid, or finds no new place for
// the vertices where the feature crosses the rim. The features are the faces
// that another feature made than the one that made the drafted faces (by
// their names' feature, `F2` in `F2:side0`), joined to each other along
// edges, that meet the rest of the body and come within `reach` (how far
// the draft moves a face) of the drafted faces. They are taken away (their
// neighbours grown along their own surfaces until they meet, as Delete Face
// does), the plain body is drafted, and the regions they took out of the
// body are cut out of the drafted body again and the regions they added
// joined to it again: a protrusion then hangs over the tilted side, a
// cut-out breaks out through it.
//
// Refused in words (DraftRefused) where that would change a feature
// instead of the drafted faces: where the draft adds material in front of
// a cut-out that breaks out through a drafted face (it would close it), or
// takes material away under a protrusion standing on a drafted face (it
// would come apart from the body), or the body would fall into pieces.
// None when the body holds no such feature, they cannot be taken away, or
// the regions do not account for the change of volume. Throws where the
// draft of the plain body or a boolean fails (the caller then reports the
// draft's own failure). Where a feature within reach was found but this way
// fails (none or a throw), `why` (when given) says so in words, completing
// "a feature standing at their edge ..." (mitcad#3385): it cannot be taken
// away, the drafted faces cannot be tilted without it either, it cannot be
// put back. The kernel gets a time to take the features away (20 s,
// mitcad#3614): a removal that grows a rounding across a feature can run
// for minutes; past it, it counts as one that cannot be taken away.
// With MITCAD_DRAFT_TRACE set, writes the line to stderr: where the draft's
// ways past features and roundings stop.
void draft_trace(const std::string& line);
// Whether MITCAD_DRAFT_TRACE is set.
bool draft_tracing();

// A draft the geometry kernel could not make, or made invalid (mitcad#6526),
// with MITCAD_DRAFT_TRACE set, on stderr: `why` with the shape it is about
// (`at`, may be null: its kind, its box and the faces of the body that hold
// it), the pull direction and the angle, and each drafted face with its
// neutral plane, numbered as DRAW's `explode <body> f` numbers it. With
// MITCAD_DRAFT_DUMP naming a folder as well, the body and the invalid result
// (`made`, may be null) go there as draft-<stamp>-<n>-input.brep and
// -result.brep, so that the draft can be made again alone in DRAW.
void trace_failed_draft(const Shape& body, const std::vector<int>& faces, const std::vector<gp_Pln>& neutrals,
                        const gp_Dir& pull, double angle, const std::string& why, const TopoDS_Shape& at,
                        const TopoDS_Shape& made);

struct DraftRefused : std::runtime_error {
  using std::runtime_error::runtime_error;
};
std::optional<ShapePtr> draft_past_features(const Shape& body, const std::vector<int>& faces,
                                            const std::vector<int>& drafted, double reach, const DraftOf& draft,
                                            std::string* why = nullptr);

// The draft of `faces` of `body` (made by `draft`) where the body holds a
// closed hollow (a solid of more than one shell, as a shell with no face
// removed leaves it; mitcad#3115). The draft tilts the outer faces only, so
// an inward draft steeper than the wall allows drives a drafted face
// through the wall into the hollow: the kernel's draft then fails, gives an
// invalid shape, or gives faces of the outer shell that cut through the
// inner one (which the validity check does not see, as it checks shells
// one by one). Refused in words (std::invalid_argument) where a hollow
// reaches out of the outer shell drafted (the body's own result, or where
// that failed, the body without its hollows drafted alike); else the
// draft's own result or failure.
ShapePtr draft_keeping_hollows(const Shape& body, const std::vector<int>& faces, const DraftOf& draft);

} // namespace mitcad::geometry::detail
