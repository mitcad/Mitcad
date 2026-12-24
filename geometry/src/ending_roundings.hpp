// SPDX-License-Identifier: MIT
#pragma once

// A rounding of an edge that dissolves, at its end, into an earlier
// rounding (mitcad#6050, MitCad Cloud report #2276).
//
// Where a slot's ceiling bends down into the slot's end through a rounding,
// and the corner between that end and an outer wall is rounded too, the two
// roundings meet in a corner face that narrows to a point: the sharp edge
// between the wall and the ceiling ends there, and past that point the
// corner face takes its place, a rounding whose radius grows from nothing to
// the earlier rounding's. Every other edge at the point lies between
// tangent faces, so no sharp edge goes on and no tangent chain runs past it,
// and the geometry kernel has no corner for the end of the edge's own
// rounding there.
//
// The ball of the edge's rounding does not stop at that point. It rolls on
// along the wall and the bend, on which it rests as it rests on the ceiling,
// until the corner face is rounded as widely as the ball: from there on the
// earlier rounding has taken away what the ball would. The rounding is
// therefore the ball's along the sharp edge the wall and the bend have
// without the earlier rounding of their corner, cut off by that rounding's
// faces. Built so: the body with that earlier rounding filled back to the
// sharp edge, the edge and what goes on from it rounded there at the full
// size, the space filled cut out again (cutouts.hpp's cut_out_again).

#include <optional>
#include <string>
#include <utility>
#include <vector>

#include "cutouts.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

struct EndingRoundings {
  // The body with the earlier roundings the selected edges end in filled
  // back to sharp edges, the sets of its edges (the selected edges' images
  // and the edges that go on from them), and the space filled (`recut`).
  Cutouts cutouts;
  // The edges of that body that go on from a selected edge past the point
  // where it ended, each with the input's edge it goes on from.
  std::vector<std::pair<int, int>> carried_on;
};

// The above for the selected edges of `body` (`owner`, by edge: the set
// index, negative for none). An end of a selected convex edge counts where
// no other selected edge meets it, every other edge at its vertex lies
// between tangent faces (or nearly so, as the kernel's corner faces are),
// and just one face at the vertex turns there from one of the edge's faces
// to the other: that face narrows to the point. From it the earlier
// rounding is followed, face by face through the edges across it, each face
// with one edge across it at its far end and one along each side into a
// face it is tangent to, up to an edge across which the next face is not
// tangent. None where no selected edge ends so, or where the
// faces beside that rounding cannot be continued to one valid solid larger
// than the body (never throws but for cancelling). `body` is a working copy
// (history.hpp): the removal of the faces may write into its sub-shapes.
// `why` says, for a developer's trace, why an earlier rounding a selected
// edge ends in was not filled; empty where no selected edge ends so and no
// face narrows to an end of one.
std::optional<EndingRoundings> fill_ending_roundings(const Shape& body, const std::vector<int>& owner,
                                                     std::string& why);

} // namespace mitcad::geometry::detail
