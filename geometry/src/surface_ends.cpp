// SPDX-License-Identifier: MIT
#include "surface_ends.hpp"

#include <algorithm>
#include <cmath>

#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Precision.hxx>
#include <gp_Pnt.hxx>

namespace mitcad::geometry::detail {
namespace {

// How far apart the ends of a surface may be and still be one.
constexpr double kEndsMeet = 1.0e-6;

} // namespace

// Whether the curve's two ends are one point: measured, as IsClosed of a
// spline takes its ends for one only within 1.5e-8 mm.
bool ends_meet(const occ::handle<Geom_Curve>& curve) {
  if (curve->IsClosed() || curve->IsPeriodic()) {
    return true;
  }
  const double first = curve->FirstParameter();
  const double last = curve->LastParameter();
  return !Precision::IsInfinite(first) && !Precision::IsInfinite(last) &&
         curve->Value(first).Distance(curve->Value(last)) <= kEndsMeet;
}

// The first and the last row of poles are the curves the surface ends on, and
// these are nowhere farther apart than their poles are, and what the
// difference of the weights moves a point within the row's extent.
bool ends_meet(const occ::handle<Geom_Surface>& surface, bool in_u) {
  if (in_u ? surface->IsUClosed() || surface->IsUPeriodic() : surface->IsVClosed() || surface->IsVPeriodic()) {
    return true;
  }
  // A swept curve's surface ends where its curve does.
  if (const auto extrusion = occ::down_cast<Geom_SurfaceOfLinearExtrusion>(surface)) {
    return in_u && ends_meet(extrusion->BasisCurve());
  }
  if (const auto revolution = occ::down_cast<Geom_SurfaceOfRevolution>(surface)) {
    return !in_u && ends_meet(revolution->BasisCurve());
  }
  const occ::handle<Geom_BSplineSurface> spline = occ::down_cast<Geom_BSplineSurface>(surface);
  if (spline.IsNull()) {
    return false;
  }
  // (A row of poles is the curve at that end only where the knot there is
  // repeated once more than the degree.)
  const int full = (in_u ? spline->UDegree() : spline->VDegree()) + 1;
  const int first_knot = in_u ? spline->UMultiplicity(1) : spline->VMultiplicity(1);
  const int last_knot =
      in_u ? spline->UMultiplicity(spline->NbUKnots()) : spline->VMultiplicity(spline->NbVKnots());
  if (first_knot != full || last_knot != full) {
    return false;
  }
  const int last = in_u ? spline->NbUPoles() : spline->NbVPoles();
  const int along = in_u ? spline->NbVPoles() : spline->NbUPoles();
  const gp_Pnt start = spline->Pole(1, 1);
  double apart = 0.0;
  double extent = 0.0;
  double weights = 0.0;
  for (int i = 1; i <= along; ++i) {
    const gp_Pnt a = in_u ? spline->Pole(1, i) : spline->Pole(i, 1);
    const gp_Pnt b = in_u ? spline->Pole(last, i) : spline->Pole(i, last);
    const double weight_a = in_u ? spline->Weight(1, i) : spline->Weight(i, 1);
    const double weight_b = in_u ? spline->Weight(last, i) : spline->Weight(i, last);
    apart = std::max(apart, a.Distance(b));
    extent = std::max(extent, start.Distance(a));
    weights = std::max(weights, std::abs(weight_b / weight_a - 1.0));
  }
  return weights < 0.5 && apart + 2.0 * weights / (1.0 - weights) * extent <= kEndsMeet;
}

void say_closed(const occ::handle<Geom_BoundedSurface>& surface, bool in_u) {
  const occ::handle<Geom_BSplineSurface> spline = occ::down_cast<Geom_BSplineSurface>(surface);
  if (spline.IsNull() || (in_u ? spline->IsUClosed() : spline->IsVClosed())) {
    return;
  }
  const int last = in_u ? spline->NbUPoles() : spline->NbVPoles();
  const int along = in_u ? spline->NbVPoles() : spline->NbUPoles();
  for (int i = 1; i <= along; ++i) {
    if (in_u) {
      spline->SetWeight(last, i, spline->Weight(1, i));
    } else {
      spline->SetWeight(i, last, spline->Weight(i, 1));
    }
  }
}

} // namespace mitcad::geometry::detail
