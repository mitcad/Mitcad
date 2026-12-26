// SPDX-License-Identifier: MIT
#pragma once

// Boxes of shapes over their trimmed faces (mitcad#2020): the analysis
// library's (mitcad/analysis/trimmed_box.hpp, mitcad#2668), which its own
// boxes share, under the geometry library's names. For the geometry
// library's sources and tests, which link the analysis library.

#include "mitcad/analysis/trimmed_box.hpp"

namespace mitcad::geometry {

using analysis::box_holds_face;
using analysis::trimmed_box;
using analysis::trimmed_face_box;

} // namespace mitcad::geometry
