// SPDX-License-Identifier: MIT
#pragma once

// A rounding that ends where the face beside it runs tangentially into
// another (mitcad#6518, GitHub #1886).
//
// A leg under a tube is joined to the tube's flat end by a rounding of 10.
// The leg's inner edge, rounded with 1 and Tangent Chain off, ends where that
// rounding rises: a rounding carried straight on would run into it, so it
// turns up along the curve between the rounding of 10 and the tube's bore. At
// that curve's upper end the rounding of 10 (a concave cylinder) runs
// tangentially into the plane of the tube's end, and the curve into the
// bore's circle. The geometry kernel has no corner there: the ball's contact
// on the bore is far from the circle at that point.
//
// The ball does not stop there. It rolls on between the bore and the
// cylinder continued past its face, where the cylinder lies outside the body
// beyond the plane, and the plane cuts the rounding off: it thins out along
// the circle until its contact on the bore meets it. A rounding of the circle
// itself is another shape.
//
// Built so: the space between the plane and the cylinder continued is filled
// beside the edge, past where the rounding thins out; on that body the curve
// goes on as the edge between the bore and the cylinder; it is rounded at the
// full size, and the space is cut out again (cutouts.hpp's cut_out_again).

#include <optional>
#include <string>
#include <utility>
#include <vector>

#include "cutouts.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

struct TangentEnds {
  // The body with the spaces filled, the sets of its edges (the selected
  // edges', the edges they run on into and what goes on from those through
  // the spaces), and the spaces (`recut`).
  Cutouts cutouts;
  // By edge of the input: its image on that body, -1 for none looked for.
  std::vector<int> images;
  // The edges of that body the roundings run on along, each with the
  // selected edge of the input it is the rounding of.
  std::vector<std::pair<int, int>> run_on;
  // The same for the input's own edges, not selected, they run on into.
  std::vector<std::pair<int, int>> run_into;
};

// The above for the selected edges of `body` (`owner`, by edge: the set
// index, negative for none); `radii`: each set's radius, 0 for a set whose
// edges are not looked at (one with its tangent chain, or a radius that
// changes along the edge).
//
// From each end of a selected edge no other selected edge meets, the
// rounding runs on into the one edge that continues it tangentially, as long
// as that edge rises before it (it bends towards the open side of a face
// beside the edge before, so that a rounding carried straight on would run
// into the material), to the first vertex where
// - three edges meet: the edge (convex), the smooth edge between a concave
//   cylinder beside it and a plane, and the edge between that plane and the
//   other face beside it, which continues it;
// - the cylinder, continued past the plane, lies outside the body;
// - the other face is a plane or cylinder square to that plane.
// None where there is no such vertex, where the ball never thins out behind
// the plane, where something else of the body stands in the space, or where
// the body filled is not one valid solid with the edges found on it (never
// throws but for cancelling). `before_run_out`: only where every such end
// lies past the end of its selected edge (`run_into`) and has a cylinder as
// its other face, so that the edges run on into are curves between two round
// faces; else none, with `why` empty. `body` is a working copy
// (history.hpp). `why` says, for a developer's trace, why such an end was not
// filled; empty where there is none.
std::optional<TangentEnds> fill_tangent_ends(const Shape& body, const std::vector<int>& owner,
                                             const std::vector<double>& radii, bool before_run_out,
                                             std::string& why);

} // namespace mitcad::geometry::detail
