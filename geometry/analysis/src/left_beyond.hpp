// SPDX-License-Identifier: MIT
#pragma once

// Whether a clip left material on the side it was to remove (mitcad#6830).

#include <TopoDS_Shape.hxx>

#include "mitcad/analysis/section.hpp"

namespace mitcad::analysis::detail {

// Whether a face of the shape has a point farther than `margin` (mm) from
// the plane on the side its normal points to: what a boolean that removed
// that side cannot have left. OCCT's booleans may lose a crossing without an
// error or a warning, and what they give is then the whole body.
//
// Told from points of the faces themselves (on their edges, and inside a
// curved face on a grid of its parameters), so that true is certain: a face
// that ends at the plane never counts, however far its surface goes on. A
// face without a surface, or one OCCT cannot evaluate, says nothing.
bool left_beyond(const TopoDS_Shape& shape, const Plane& plane, double margin);

} // namespace mitcad::analysis::detail
