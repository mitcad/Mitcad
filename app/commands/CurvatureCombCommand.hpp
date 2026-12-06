// SPDX-License-Identifier: MIT
#pragma once

// Inspect > Curvature Comb (mitcad#2520, app/COMMANDS.md "Curvature Comb"):
// the combs of picked sketch curves (of 2D and 3D sketches, mitcad#3636)
// and edges drawn over the view while the panel is open, with the
// inflection points marked, each curve's tightest bend marked with its
// radius, the portions under an optional Radius Limit in the under-limit
// color and, with Read Radius on, the radius at a clicked place with its
// osculating circle. OK keeps it in the Analysis folder
// (CurvatureCombAnalysis.hpp).

namespace mitcad {

struct CommandDef;

CommandDef curvatureCombCommand();

} // namespace mitcad
