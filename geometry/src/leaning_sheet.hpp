// SPDX-License-Identifier: MIT
#pragma once

// The walls a tapered surface extrusion sweeps from a chain of curves
// (mitcad#6980): each curve moves sideways as it rises, by the height times
// its interval's slope. A line's wall is its leaned plane, an arc's (its
// plane square to the way up) its cone or cylinder, any other curve's the
// surface ruled from it to its offset. The faces are put together from
// their shared edges; nothing is sewn. Internal to the geometry library.

#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// The walls between two heights along the way up, measured from where the
// curves lie. At the height h the curves lie h * slope to their left as the
// chain runs, seen against the view (right where that is negative).
struct LeaningSpan {
  double from = 0.0;
  double to = 0.0; // > from
  double slope = 0.0;
};

// One shell of the chain's walls, a face "<feature>:side(<curve>)" per curve
// and span, faces looking the way an untapered extrusion's do. `chain`:
// curves end to end, each running along it, moved by `shift` first. `view`:
// the sides' left and right are seen against it (the sketch normal); the way
// up runs along it, or against it with `against`. `spans`: one, or two that
// meet at the height 0, rising. Throws in words, the curve named in the
// error's detail, where a wall folds, the walls cross, or a corner cannot
// be made.
ShapePtr leaning_walls(const std::string& feature, const Path& chain, const gp_Vec& shift, const gp_Dir& view,
                       bool against, const std::vector<LeaningSpan>& spans);

} // namespace mitcad::geometry::detail
