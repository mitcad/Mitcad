// SPDX-License-Identifier: MIT
#pragma once

// Curve and surface fitting shared by the lofts with end conditions and
// rails and by blends that need surfaces of their own: interpolation with
// prescribed end derivatives, vector fields in a curve's own basis,
// polynomial forms of rational curves, and Gordon surfaces through curve
// networks. Internal to the geometry library.

#include <array>
#include <functional>
#include <memory>
#include <optional>
#include <vector>

#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <NCollection_Array1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

class math_Gauss;

namespace mitcad::geometry::detail {

// Derivatives prescribed at one end of an interpolation, with respect to its
// parameter: none, the first, or the first and the second.
struct EndDerivatives {
  std::optional<gp_Vec> first;
  std::optional<gp_Vec> second; // only together with `first`

  int count() const { return first ? (second ? 2 : 1) : 0; }
};

// The B-spline basis that interpolates values at increasing parameters
// together with `start` and `end` derivatives (0, 1 or 2 each) at the first
// and the last parameter: degree 3, or 5 when a second derivative is given,
// lower when there are fewer conditions (one less than their number); knots
// by averaging the parameters, each end repeated once per derivative, so
// the Schoenberg-Whitney conditions hold. The basis depends only on the
// parameters and the numbers of derivatives, so the rows of a surface
// interpolated with it share their knots.
//
// `inner` (mitcad#4669, a loft crossing inner sections at right angles):
// per parameter, whether a first derivative is given there too; only inner
// parameters take one (the ends take `start` and `end`). Each such site is
// repeated once, as the ends' are, and solve() takes the derivatives in
// order after the values.
class EndInterpolation {
public:
  EndInterpolation(std::vector<double> parameters, int start, int end, std::vector<bool> inner = {});
  ~EndInterpolation();
  EndInterpolation(EndInterpolation&&) noexcept;
  EndInterpolation& operator=(EndInterpolation&&) noexcept;

  int degree() const { return m_degree; }
  int pole_count() const { return static_cast<int>(m_sites.size()); }
  const NCollection_Array1<double>& knots() const { return m_knots; }
  const NCollection_Array1<int>& multiplicities() const { return m_mults; }

  // The poles of one coordinate: `values` at the parameters, `start` and
  // `end` the derivatives (first, then second) at the ends, `inner` the
  // first derivatives at the inner parameters the basis was made with, in
  // their order.
  std::vector<double> solve(const std::vector<double>& values, const std::vector<double>& start,
                            const std::vector<double>& end, const std::vector<double>& inner = {}) const;

private:
  std::vector<double> m_parameters;
  int m_start = 0;
  int m_end = 0;
  std::vector<bool> m_inner;
  int m_degree = 1;
  std::vector<double> m_sites;
  NCollection_Array1<double> m_knots;
  NCollection_Array1<int> m_mults;
  std::unique_ptr<math_Gauss> m_solver;
};

// The interpolation of values at increasing parameters by a piecewise cubic
// Hermite curve (continuous in its tangent, not its curvature), as the
// stored lofts through three or more sections are made: the tangent at an
// inner value is the derivative of the parabola through it and its two
// neighbours, and at an end the one for which the first piece is the parabola
// that leaves the end and arrives with the inner tangent. Periodic: the last
// value joins the first (`parameters` has one more entry, where the curve
// closes) and every tangent is a neighbours' one. Cubic B-spline form with
// triple inner knots; the rows of a surface share the basis, like
// EndInterpolation.
//
// `cubic` (mitcad#4669): the cubic form also for three points open, so that
// a tangent given at the middle one can be held (solve's `given`).
class HermiteInterpolation {
public:
  HermiteInterpolation(std::vector<double> parameters, bool periodic, bool cubic = false);

  // 3, or 2 for three points open: the parabola through them, one quadratic
  // piece (what the two cubic pieces of Hermite tangents come to).
  int degree() const { return m_degree; }
  bool periodic() const { return m_periodic; }
  int pole_count() const { return m_poles; }
  const NCollection_Array1<double>& knots() const { return m_knots; }
  const NCollection_Array1<int>& multiplicities() const { return m_mults; }

  // The poles of one coordinate (of the homogeneous ones, for a rational
  // curve) from the values. `given` (mitcad#4669; empty, or one per value):
  // the tangent at a value where it has one, in place of the parabola's;
  // an open curve's end tangents then follow the inner ones as before.
  std::vector<double> solve(const std::vector<double>& values,
                            const std::vector<std::optional<double>>& given = {}) const;

private:
  std::vector<double> m_parameters;
  bool m_periodic = false;
  int m_degree = 3;
  int m_poles = 0;
  NCollection_Array1<double> m_knots;
  NCollection_Array1<int> m_mults;
};

// The blending of values at increasing parameters that never carries the
// curve beyond its neighbouring values (mitcad#2533, the sections of a loft
// along rails): one Bezier piece per span, each value's derivatives zero
// at every inner parameter, so that between two neighbouring values the
// curve is a blend of those two alone, its weights the Bezier basis's and
// never negative (the interpolations above, through three or more values,
// give some value a negative weight between its neighbours). The ends take
// `start` and `end` derivatives (0, 1 or 2 each); an end without one stays
// still there as the inner values do. Cubic (continuous in the first
// derivative), quintic when a second derivative is given (continuous in
// the second); the inner parameters are knots of multiplicity `degree`,
// the curve passing through its value there. The interface is
// EndInterpolation's, and the rows of a surface share the basis.
class BlendInterpolation {
public:
  BlendInterpolation(std::vector<double> parameters, int start, int end);

  int degree() const { return m_degree; }
  int pole_count() const { return m_degree * (static_cast<int>(m_parameters.size()) - 1) + 1; }
  const NCollection_Array1<double>& knots() const { return m_knots; }
  const NCollection_Array1<int>& multiplicities() const { return m_mults; }

  // The poles of one coordinate (of the homogeneous ones, for a rational
  // curve): `values` at the parameters, `start` and `end` the derivatives
  // (first, then second) at the ends.
  std::vector<double> solve(const std::vector<double>& values, const std::vector<double>& start,
                            const std::vector<double>& end) const;

private:
  std::vector<double> m_parameters;
  int m_start = 0;
  int m_end = 0;
  int m_degree = 3;
  NCollection_Array1<double> m_knots;
  NCollection_Array1<int> m_mults;
};

// The polynomial B-spline curve through the points at the parameters with
// the end derivatives (see EndInterpolation).
occ::handle<Geom_BSplineCurve> interpolate_with_ends(const std::vector<gp_Pnt>& points,
                                                     const std::vector<double>& parameters,
                                                     const EndDerivatives& start,
                                                     const EndDerivatives& end);

// A vector field along a non-periodic B-spline curve in the curve's own
// basis (its knots, degree and weights): the vectors D_k with
// sum_k R_k(u) D_k = f(u) at the Greville abscissae of the curve, R_k its
// rational basis. A field that is an affine image of the curve is
// reproduced exactly.
std::vector<gp_Vec> fit_field(const Geom_BSplineCurve& curve, const std::function<gp_Vec(double)>& f);

// The curve as a polynomial B-spline: rational curves (arcs, ellipses) are
// approximated within `tolerance`, so that curves of different kinds get
// common weights. Polynomial curves come back as they are.
occ::handle<Geom_BSplineCurve> polynomial(const occ::handle<Geom_BSplineCurve>& curve,
                                          double tolerance = 1.0e-7);

// The Gordon surface through a network: profiles along the surface's u at
// increasing v, guides along v; every profile must meet every guide. Exact
// construction only; throws with the reason when it fails or when the
// surface strays from a curve by more than `tolerance`.
occ::handle<Geom_BSplineSurface> gordon_surface(const std::vector<occ::handle<Geom_Curve>>& profiles,
                                                const std::vector<occ::handle<Geom_Curve>>& guides,
                                                double tolerance);

} // namespace mitcad::geometry::detail
