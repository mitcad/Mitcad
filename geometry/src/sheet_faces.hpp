// SPDX-License-Identifier: MIT
#pragma once

// Faces of a surface body made anew: shared by Match Surface and Fair
// Surface (surface_fills.cpp, where they are defined) and Rebuild Surface
// (rebuild_surface.cpp). Internal to the geometry library.

#include <map>
#include <utility>

#include <TopoDS_Face.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// Faces made anew are sewn to their neighbours within this.
inline constexpr double kFaceSewing = 1.0e-3;

// How far in U and in V a curve on the face may run off a line of constant
// parameter and still be taken for it: a ten-millionth of the face's range,
// or what `within` millimetres come to there, when that is more.
std::pair<double, double> parameter_slack(const TopoDS_Face& face, double within);

// Whether the face is bounded by its surface's parameter range alone, its
// edges off the range's sides by at most `within` millimetres (0: by
// rounding only): sewing leaves a face's edges where they met its
// neighbours'.
bool natural(const TopoDS_Face& face, double within = 0.0);

// The body's faces with some replaced (by index), sewn again; names kept.
ShapePtr replaced(const Shape& body, const std::map<int, TopoDS_Face>& faces);

// Refuses a mesh body and a solid; `what` names the operation.
void require_sheet(const Shape& body, const char* what);

} // namespace mitcad::geometry::detail
