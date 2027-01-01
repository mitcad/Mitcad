// SPDX-License-Identifier: MIT
#pragma once

// Whether a straight segment lies on a face (mitcad#8106: a 3D sketch's Line
// limited to a face). The shapes are left as they are.

#include <optional>

#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

namespace mitcad::geometry {

// Whether the segment from `a` to `b` lies on `faces` (a face, or the pieces
// of a split one) over its whole length, within 1e-6 mm: on the trimmed
// face, not over a hole or a notch and not past the boundary, which itself
// is on the face. For two points at one place, whether that place is. None
// when it cannot be found out (a face without a surface, a failed boolean).
std::optional<bool> segment_on_face(const TopoDS_Shape& faces, const gp_Pnt& a, const gp_Pnt& b);

} // namespace mitcad::geometry
