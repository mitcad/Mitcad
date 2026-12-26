// SPDX-License-Identifier: MIT
#pragma once

// The search past the narrow faces (fill_overflow, cutouts.hpp) shared by
// the dressups of one body (mitcad#6804): a group of edges that several
// candidate definitions of an imported fillet hold is searched for once,
// also where they are built side by side (shared_work.hpp). The search of
// one reported design's last rounding was made up to five times over with
// the same numbers, 282 s of threads' time in all.

#include <optional>
#include <vector>

#include "cutouts.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

struct OverflowSearch {
  // The copy of the body the search was made on: the same faces, edges and
  // vertices with the same numbers and names as the body asked for
  // (same_in_order). What the search found shares its parts; to be read
  // only, as other threads may read it.
  ShapePtr body;
  // As fill_overflow gives them.
  std::optional<Cutouts> cleared;
  OverflowFound found;
  // Whether an earlier search, or another thread's, gave it. (Its seconds in
  // `found` are 0 then.)
  bool taken = false;
};

// fill_overflow on a copy of `body` with these arguments. Taken from the
// same search made before where there is no `reach` (a function cannot be
// compared): the same body, the same edges selected and the same numbers.
// The search asks nothing else, `owner`'s sets only being handed on. One
// that did not run to its end, or ran out of memory, is not taken by others.
// `parts` is used where the search is made here.
OverflowSearch shared_overflow(const Shape& body, const std::vector<int>& owner, double contact, double steepness,
                               bool walls_too, bool at_corners, const OverflowReach* reach, bool sectors,
                               bool short_ends, bool past_known_empty, OverflowParts& parts);

} // namespace mitcad::geometry::detail
