// SPDX-License-Identifier: MIT
#pragma once

// The outline of a whole body seen along a direction (mitcad#8213): what
// Project of a body gives a sketch, the body as the sketch's normal sees it.
// Lengths are millimetres. The shape is left as it is.

#include <vector>

#include <gp_Dir.hxx>

#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/sketch_ref.hpp"

namespace mitcad::geometry {

// The boundary of all that lies behind or in front of the body along
// `direction`: closed loops round what a line along the direction meets, and
// inside them round each opening such a line passes through. The curves lie
// in one plane at right angles to the direction, through the middle of the
// body's box. A line, circle or ellipse that the body's edges cut into
// pieces is one curve; no curve is listed twice, and none runs between two
// covered regions (a step, a blind pocket). Lines, circles and ellipses are
// exact, also of round edges seen edge on or at an angle; splines are the
// body's own edges projected exactly, or the outline of a curved face as
// face_silhouettes has it. The body is its solids, or the surfaces of a body
// without any. Throws when a loop does not close, and for a surface that
// covers nothing because it is seen edge on.
std::vector<ModelCurve> body_outline(const Shape& body, const gp_Dir& direction);

} // namespace mitcad::geometry
