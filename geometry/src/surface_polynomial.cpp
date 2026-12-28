// SPDX-License-Identifier: MIT
#include "surface_polynomial.hpp"

#include <cmath>
#include <cstddef>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>

#include <GeomAbs_Shape.hxx>
#include <GeomConvert_ApproxSurface.hxx>

#include "mitcad/geometry/user_error.hpp"

namespace mitcad::geometry::detail {

namespace {

// Stations in a span between two knots, each way.
constexpr int kSpanSteps = 8;

// The parameters at the knots and at the stations between them.
std::vector<double> stations(const std::vector<double>& knots) {
  std::vector<double> made;
  for (std::size_t i = 0; i + 1 < knots.size(); ++i) {
    for (int step = 0; step < kSpanSteps; ++step) {
      made.push_back(knots[i] + (knots[i + 1] - knots[i]) * step / kSpanSteps);
    }
  }
  made.push_back(knots.back());
  return made;
}

} // namespace

SurfaceMiss farthest_apart(const occ::handle<Geom_BSplineSurface>& given,
                           const occ::handle<Geom_BSplineSurface>& made) {
  std::vector<double> u_knots;
  for (int i = 1; i <= made->NbUKnots(); ++i) {
    u_knots.push_back(made->UKnot(i));
  }
  std::vector<double> v_knots;
  for (int j = 1; j <= made->NbVKnots(); ++j) {
    v_knots.push_back(made->VKnot(j));
  }
  const std::vector<double> along_v = stations(v_knots);
  SurfaceMiss worst;
  for (const double u : stations(u_knots)) {
    for (const double v : along_v) {
      const gp_Pnt at = given->Value(u, v);
      const double apart = at.Distance(made->Value(u, v));
      if (std::isnan(apart)) {
        return {apart, at};
      }
      if (apart > worst.distance) {
        worst = {apart, at};
      }
    }
  }
  return worst;
}

occ::handle<Geom_BSplineSurface> polynomial_surface(const occ::handle<Geom_BSplineSurface>& surface,
                                                    double tolerance) {
  occ::handle<Geom_BSplineSurface> s = occ::down_cast<Geom_BSplineSurface>(surface->Copy());
  if (s->IsUPeriodic()) {
    s->SetUNotPeriodic();
  }
  if (s->IsVPeriodic()) {
    s->SetVNotPeriodic();
  }
  if (!s->IsURational() && !s->IsVRational()) {
    return s;
  }
  const GeomConvert_ApproxSurface approx(s, 1.0e-2 * tolerance, GeomAbs_C2, GeomAbs_C2, 11, 11, 400, 1);
  const auto refusal = [tolerance](const std::string& how, const std::vector<ErrorPlace>& places) {
    std::ostringstream detail;
    detail << "boundary surface: the rational surface through the curves could not be made polynomial within "
           << tolerance << " mm" << how;
    return std::invalid_argument(
        placed_error("boundary surface: the surface through the curves is not smooth enough to be brought to a face "
                     "or a plane along an outer curve",
                     detail.str(), places));
  };
  if (!approx.HasResult()) {
    throw refusal("", {});
  }
  // Written so that an error that is no number is refused too.
  if (!(approx.MaxError() <= tolerance)) {
    std::ostringstream how;
    how << ": " << approx.MaxError() << " mm off";
    throw refusal(how.str(), {});
  }
  // MaxError() is the kernel's sum of what it left out of its patches. Where
  // the surface's second derivative jumps at a knot, the patches on the two
  // sides share one value of it there, which is wrong for one of them, and
  // that is in no error of the kernel's: measured here.
  const SurfaceMiss miss = farthest_apart(s, approx.Surface());
  if (!(miss.distance <= tolerance)) {
    std::ostringstream how;
    how << ": " << miss.distance << " mm off at (" << miss.at.X() << ", " << miss.at.Y() << ", " << miss.at.Z()
        << "), of which the approximation reported " << approx.MaxError() << " mm";
    throw refusal(how.str(), {point_place(miss.at)});
  }
  return approx.Surface();
}

} // namespace mitcad::geometry::detail
