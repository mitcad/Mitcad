// SPDX-License-Identifier: MIT
#pragma once

// The corner past a concave rounding's end (mitcad#5617): whether the
// corner between the edge's two planes, just past the end's plane, holds
// only the body's material, told without a boolean on the body.
//
// filled_on_past_ends (dressup.cpp, mitcad#5061) cuts a wedge in that corner,
// run along the edge's line through the whole body, out of the body, and
// goes on only where a piece of air in it touches the end's plane. At the
// lower end of a pocket's upright corner the corner past the end lies under
// the pocket's floor, in material, and that boolean found no air: 0.55 to
// 0.9 s of a 1.5 to 2.9 s rounding on a body of 800 faces, for four ends.
// (It asks this, and cuts the wedge, on the body's part near the end since
// mitcad#6440: `solid` may be such a part that holds the corner.)

#include <string>

#include <BRepClass3d_SolidClassifier.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

namespace mitcad::geometry::detail {

// Whether the prism of the triangle `apex`, `apex` + `first`, `apex` +
// `second` moved along `along` (at right angles to both) from the end's
// plane (through `apex`) to `depth` past it lies, inside, in `solid`'s
// material only: no face of the body reaches into it and a point inside it
// is in the material (`classifier`, made on `solid`). `first` and `second`
// lie on the two planes of the edge, so the triangle's sides from `apex`
// lie on them. Faces whose box is clear of the prism, faces that lie
// wholly behind the end's plane (as `near` allows) and flat faces on the
// end's plane or on one of the edge's two planes (within `near`) cannot
// reach into it; any other face near it leaves the question open (false),
// as does a point that is not inside. Where true, no piece of air in the
// corner touches the end's plane: such a piece holds points inside the
// prism near that plane. `depth` larger than `near`. Never throws.
//
// Where false and `why` is given, it says in words why the question stays
// open, for the trace of the end planes (MITCAD_TRACE_END_PLANES,
// mitcad#5641: whether the reported design's pocket corners end on a flat
// floor at right angles to the edge, and if not which face reaches into
// the corner): the first face that reaches into it (its kind and how far
// past the end's plane it lies), or the middle point's state.
bool corner_past_end_filled(const TopoDS_Shape& solid, BRepClass3d_SolidClassifier& classifier, const gp_Pnt& apex,
                            const gp_Vec& first, const gp_Vec& second, const gp_Dir& along, double depth,
                            double near, std::string* why = nullptr);

} // namespace mitcad::geometry::detail
