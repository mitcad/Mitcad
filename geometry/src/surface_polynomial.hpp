// SPDX-License-Identifier: MIT
#pragma once

// A B-spline surface without weights, so that corrections can be added to
// its poles (Boundary Surface's network meeting faces, mitcad#4571).
// Internal to the geometry library.

#include <Geom_BSplineSurface.hxx>
#include <Standard_Handle.hxx>
#include <gp_Pnt.hxx>

namespace mitcad::geometry::detail {

// Where a surface lies farthest from another at the same parameters: the
// distance (mm), and the point of the first.
struct SurfaceMiss {
  double distance = 0.0;
  gp_Pnt at;
};

// How far `made` lies from `given`, both open and over the same parameters,
// at the knots of `made` and at seven stations between each two, each way;
// a distance that is no number is told at once.
SurfaceMiss farthest_apart(const occ::handle<Geom_BSplineSurface>& given,
                           const occ::handle<Geom_BSplineSurface>& made);

// The surface as a polynomial, open B-spline, a copy: as it is when it has
// no weights, else approximated, continuous in its second derivative, to a
// hundredth of `tolerance` (mm). Refused in words (placed_error) when the
// approximation is left more than `tolerance` off (mitcad#7052), by the
// kernel's MaxError() or as measured (farthest_apart): the kernel keeps a
// result that misses what it was asked, and of a surface whose own second
// derivative jumps at a knot its MaxError() does not tell the miss.
occ::handle<Geom_BSplineSurface> polynomial_surface(const occ::handle<Geom_BSplineSurface>& surface,
                                                    double tolerance);

} // namespace mitcad::geometry::detail
