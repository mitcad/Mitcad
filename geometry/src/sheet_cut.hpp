// SPDX-License-Identifier: MIT
#pragma once

// A surface body cut by a solid tool (mitcad#8126): Cut's result for a target
// without solids, whose pieces the boolean's FaceNamer::pieces (one per
// solid) does not hold. Internal to the geometry library.

#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

struct SheetCut {
  // Whether the tool takes any of the surface away. A tool that misses it,
  // or only touches it (its cap on a face, its side tangent to one), does
  // not.
  bool changed = false;
  // What is left, in geometric order, each piece open at the cut and without
  // solids or caps; none when the whole surface lies inside the tool. Of a
  // body of several sheets apart, the first piece of each stays in the first
  // piece here, so that only what the tool splits comes apart.
  std::vector<ShapePtr> pieces;
};

// The part of `sheet` (faces, no solid) outside the solids of `tool`. The
// faces are split where the tool's faces cross them, and each split face is
// kept or taken away by points inside it, classified against the solids:
// inside goes; outside and on the tool's boundary stay. Faces keep their
// names (`#k` for the pieces of one). Throws in words where the faces cannot
// be split, or a split face has points on both sides (the kernel missed where
// the two cross); the inputs stay as they are.
SheetCut cut_sheet(const Shape& sheet, const Shape& tool);

// The part of the sheet `before` that the sheet `after`, cut out of it, lacks:
// one shape, null when it lacks nothing.
ShapePtr sheet_without(const Shape& before, const Shape& after);

} // namespace mitcad::geometry::detail
