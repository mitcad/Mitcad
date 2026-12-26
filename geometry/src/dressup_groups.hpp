// SPDX-License-Identifier: MIT
#pragma once

// The groups of a fillet's edges whose roundings cannot meet, built one
// after the other where all of them at once fail (dressup.cpp,
// groups_apart, mitcad#2165): which group's way past the narrow faces the
// build of all of them at once has run already (mitcad#5445).

#include <vector>

#include "mitcad/geometry/shape.hpp"
#include "cutouts.hpp"

namespace mitcad::geometry::detail {

// Of `groups` (each a list of edges of `body`, `owner` giving each selected
// edge's set and -1 for the others), the one whose edges have a face
// beside them that counts as narrow for a rounding reaching `contact`
// along its faces (narrower than that reach, or exactly as wide: the faces
// the fillet's way past the narrow faces works past), where it is the only
// such group; -1 where no group or several have one. The groups lie apart
// (no shared vertex, nowhere within twice the reach of each other), and
// the others take no face away: that group's way past the narrow faces is
// the one the build of all the edges at once ran, past the same faces, with
// edges of the other groups only far from them. Never throws but for
// cancelling. With `reach_at`, the reach at each place of an edge within
// `contact`, as the fillet's way past the narrow faces takes it
// (overflow_failure, mitcad#5447).
int lone_narrow_group(const Shape& body, const std::vector<int>& owner, const std::vector<std::vector<int>>& groups,
                      double contact, const OverflowReachAt* reach_at = nullptr);

// Each of `groups` that has such a face beside its edges on `body`, in
// their order (mitcad#6216): the groups whose way past the narrow faces is
// left out where edges whose roundings only touch are in groups of their
// own. Never throws but for cancelling.
std::vector<bool> narrow_groups(const Shape& body, const std::vector<int>& owner,
                                const std::vector<std::vector<int>>& groups, double contact,
                                const OverflowReachAt* reach_at = nullptr);

// What becomes of a group's way past the narrow faces beside it, where the
// geometry kernel cannot round the group as it is (groups_apart).
enum class NarrowWay {
  Run,
  // Left out where the group's rounding reaches as far as the farthest
  // reaching one of all the edges: with those it ran at that reach.
  LeftOutAtWholeReach,
  LeftOut,
};

// What the geometry kernel's rounding of one edge costs in a try, in faces'
// worth of the work every try does on the whole body (alone_first_pays).
// Measured on a reported design's edit (mitcad#5617): on a body of 800
// faces a try's work on the whole body (naming the result, its checks) took
// 0.45 to 0.6 s, about 0.6 ms a face; the kernel's rounding of four edges
// took 0.05 to 0.15 s, 12 to 40 ms an edge.
constexpr double kEdgeWorthInFaces = 40.0;

// Whether the groups of edges of one kind (the copies of a pattern's
// rounding, rounded apart) are worth trying one group of each kind alone
// at its exact size before all of them together (fillet, mitcad#3375):
// where a group fails so, all of them together fail too and that try is
// not made, saving each group's failure; where they build, the tries alone
// are spent. They are made where they cost less than half of the build of
// all the groups together, on a body of `body_faces` faces, `alone` the
// edges of each group tried alone and `all` the edges of all the groups: a
// try costs the work on the whole body (a face's worth for each face) and
// the kernel's rounding of its edges (kEdgeWorthInFaces each). On a small
// body the tries alone cost in proportion to their edges; on a large one
// a group alone costs about as much as all of them together, and the tries
// alone roughly doubled a rounding that builds (mitcad#5617: four corner
// edges apart on a body of 800 faces, the try of one 0.5 to 0.75 s, the
// build of all four 0.5 to 0.65 s).
bool alone_first_pays(int body_faces, const std::vector<int>& alone, int all);

} // namespace mitcad::geometry::detail
