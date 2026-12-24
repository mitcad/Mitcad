// SPDX-License-Identifier: MIT
// Port patch 6228 (mitcad#6228): the offset of a rational B-spline or Bezier
// surface has the right derivatives where a side of the surface is one point.
//
// There the surface has no normal of its own and the offset takes it from an
// osculating surface, which OCCT built from the poles without the weights:
// the vectors were off by up to 30 % of their length, with no error, and
// at a sharp tip the offset's point was off too.
//
// The point and every derivative up to a total order of 3 are checked at five
// points of such a side against the exact one, by EvalD1 to EvalD3 and EvalDN of
// Geom_OffsetSurface and through GeomAdaptor_Surface, on
// - caps of a sphere about the origin, whose offset by d is the cap scaled by
//   (R + d) / R: the point last or first, along u or v, and a whole sphere;
// - a horn as a Bezier surface, S = t T + t^2 R(u), T the axis and R(u) an arc
//   round it: its derivative along the side is null twice, so that two steps
//   lead to the osculating surface (without the patch it had none, and with
//   the tip along u the offset's point lay on the other side);
// - a cone to its apex (degree 1, and raised to 2), whose normal does not
//   change towards it, but is another at each parameter of the apex.
// A surface that is a line along the whole side has no normal anywhere: its
// offset must fail there, not search for one without end.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>

#include <GeomAdaptor_Surface.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array2.hxx>
#include <Standard_Failure.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kRadius = 3.0;
constexpr double kOffset = 0.75;
constexpr int kPoints = 5;
constexpr double kNear = 1.0e-8;

enum class Side { UFirst, ULast, VFirst, VLast };

// The derivative (nu, nv) of a surface, of order (0, 0) the vector to its
// point.
gp_Vec derivative(const occ::handle<Geom_Surface>& surface, double u, double v, int nu, int nv) {
  if (nu + nv == 0) return gp_Vec(surface->EvalD0(u, v).XYZ());
  return surface->EvalDN(u, v, nu, nv);
}

// The derivative (nu, nv) the offset must have, of order (0, 0) its point.
using Wanted = std::function<gp_Vec(double u, double v, int nu, int nv)>;

double off(const gp_Vec& got, const gp_Vec& want) { return (got - want).Magnitude(); }

void check_side(const char* what, const occ::handle<Geom_Surface>& basis, double distance, Side side,
                const Wanted& wanted) {
  const occ::handle<Geom_Surface> offset = new Geom_OffsetSurface(basis, distance);
  const GeomAdaptor_Surface adaptor(offset);
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  basis->Bounds(u1, u2, v1, v2);

  double by_point = 0.0;
  double by_order = 0.0;
  double by_adaptor = 0.0;
  double together = 0.0;
  for (int i = 0; i < kPoints; ++i) {
    const double part = 0.1 + 0.2 * i;
    double u = u1 + (u2 - u1) * part;
    double v = v1 + (v2 - v1) * part;
    switch (side) {
      case Side::UFirst: u = u1; break;
      case Side::ULast: u = u2; break;
      case Side::VFirst: v = v1; break;
      case Side::VLast: v = v2; break;
    }
    const gp_Vec point = wanted(u, v, 0, 0);
    by_point = std::max({by_point, off(gp_Vec(offset->EvalD0(u, v).XYZ()), point),
                         off(gp_Vec(adaptor.EvalD0(u, v).XYZ()), point)});
    for (int total = 1; total <= 3; ++total) {
      for (int nu = 0; nu <= total; ++nu) {
        const gp_Vec want = wanted(u, v, nu, total - nu);
        by_order = std::max(by_order, off(offset->EvalDN(u, v, nu, total - nu), want));
        by_adaptor = std::max(by_adaptor, off(adaptor.EvalDN(u, v, nu, total - nu), want));
      }
    }
    const Geom_Surface::ResD1 d1 = offset->EvalD1(u, v);
    const Geom_Surface::ResD2 d2 = offset->EvalD2(u, v);
    const Geom_Surface::ResD3 d3 = offset->EvalD3(u, v);
    together = std::max({together, off(d1.D1U, wanted(u, v, 1, 0)), off(d1.D1V, wanted(u, v, 0, 1)),
                         off(d2.D1V, wanted(u, v, 0, 1)), off(d2.D2U, wanted(u, v, 2, 0)),
                         off(d2.D2UV, wanted(u, v, 1, 1)), off(d2.D2V, wanted(u, v, 0, 2)),
                         off(d3.D2UV, wanted(u, v, 1, 1)), off(d3.D3U, wanted(u, v, 3, 0)),
                         off(d3.D3UUV, wanted(u, v, 2, 1)), off(d3.D3UVV, wanted(u, v, 1, 2)),
                         off(d3.D3V, wanted(u, v, 0, 3))});
  }
  std::printf("%s: the point off by at most %.3g, EvalDN %.3g, through the adaptor %.3g, EvalD1 to EvalD3 %.3g\n",
              what, by_point, by_order, by_adaptor, together);
  CHECK(by_point < kNear);
  CHECK(by_order < kNear);
  CHECK(by_adaptor < kNear);
  CHECK(together < kNear);
}

// The same surface with u and v exchanged: its normal is turned over, so its
// offset by the opposite distance is the same with u and v exchanged.
occ::handle<Geom_BSplineSurface> exchanged(const occ::handle<Geom_BSplineSurface>& surface) {
  const occ::handle<Geom_BSplineSurface> other = occ::down_cast<Geom_BSplineSurface>(surface->Copy());
  other->ExchangeUV();
  return other;
}

occ::handle<Geom_BSplineSurface> sphere_piece(double v1, double v2) {
  const occ::handle<Geom_Surface> sphere = new Geom_SphericalSurface(gp_Ax3(), kRadius);
  return GeomConvert::SurfaceToBSplineSurface(new Geom_RectangularTrimmedSurface(sphere, 0.2, 1.3, v1, v2));
}

void test_offset_of_a_sphere_cap_at_its_pole() {
  const auto scaled = [](const occ::handle<Geom_Surface>& basis) {
    return [basis](double u, double v, int nu, int nv) {
      return ((kRadius + kOffset) / kRadius) * derivative(basis, u, v, nu, nv);
    };
  };
  const occ::handle<Geom_BSplineSurface> top = sphere_piece(0.7, kPi / 2.0);
  const occ::handle<Geom_BSplineSurface> bottom = sphere_piece(-kPi / 2.0, -0.7);
  check_side("cap, the pole last along v", top, kOffset, Side::VLast, scaled(top));
  check_side("cap, the pole first along v", bottom, kOffset, Side::VFirst, scaled(bottom));

  const occ::handle<Geom_BSplineSurface> top_u = exchanged(top);
  const occ::handle<Geom_BSplineSurface> bottom_u = exchanged(bottom);
  check_side("cap, the pole last along u", top_u, -kOffset, Side::ULast, scaled(top_u));
  check_side("cap, the pole first along u", bottom_u, -kOffset, Side::UFirst, scaled(bottom_u));

  const occ::handle<Geom_BSplineSurface> whole =
      GeomConvert::SurfaceToBSplineSurface(new Geom_SphericalSurface(gp_Ax3(), kRadius));
  check_side("whole sphere, its last pole", whole, kOffset, Side::VLast, scaled(whole));
  check_side("whole sphere, its first pole", whole, kOffset, Side::VFirst, scaled(whole));
}

// S(u, t) = t T + t^2 R(u), T the z axis and R(u) a quarter circle of 1 round
// it: rational of degree 2 along u with the circle's weights, a Bezier
// surface of degree 2 along t.
occ::handle<Geom_BezierSurface> horn() {
  const double half = std::sqrt(0.5);
  const gp_Pnt circle[3] = {gp_Pnt(1.0, 0.0, 0.0), gp_Pnt(1.0, 1.0, 0.0), gp_Pnt(0.0, 1.0, 0.0)};
  const double weight[3] = {1.0, half, 1.0};
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 3);
  NCollection_Array2<double> weights(1, 3, 1, 3);
  for (int i = 0; i < 3; ++i) {
    poles.SetValue(i + 1, 1, gp_Pnt(0.0, 0.0, 0.0));
    poles.SetValue(i + 1, 2, gp_Pnt(0.0, 0.0, 0.5));
    poles.SetValue(i + 1, 3, gp_Pnt(circle[i].X(), circle[i].Y(), 1.0));
    for (int j = 1; j <= 3; ++j) weights.SetValue(i + 1, j, weight[i]);
  }
  return new Geom_BezierSurface(poles, weights);
}

void test_offset_of_a_horn_at_its_tip() {
  // The unit normal is (R - 2 t T) / sqrt(1 + 4 t^2); at t = 0 its derivatives
  // across the side are R, -2 T, -4 R and 24 T, and along it only R changes:
  // R's own derivatives are half of the horn's second ones along t.
  const auto wanted_of = [](const occ::handle<Geom_Surface>& basis, bool tip_last) {
    return [basis, tip_last](double u, double v, int nu, int nv) {
      const gp_Vec axis(0.0, 0.0, 1.0);
      gp_Vec arc = 0.5 * basis->EvalDN(u, v, nu, 2);
      gp_Vec normal(0.0, 0.0, 0.0);
      if (nv == 0) normal = arc;
      if (nv == 1 && nu == 0) normal = -2.0 * axis;
      if (nv == 2) normal = -4.0 * arc;
      if (nv == 3 && nu == 0) normal = 24.0 * axis;
      // t runs the other way: the odd derivatives across the side turn over.
      if (tip_last && nv % 2 == 1) normal.Reverse();
      return derivative(basis, u, v, nu, nv) + kOffset * normal;
    };
  };
  const occ::handle<Geom_BezierSurface> first = horn();
  check_side("horn, its tip first", first, kOffset, Side::VFirst, wanted_of(first, false));
  const occ::handle<Geom_BezierSurface> last = horn();
  last->VReverse();
  check_side("horn, its tip last", last, -kOffset, Side::VLast, wanted_of(last, true));

  const Wanted along_v = wanted_of(first, false);
  const occ::handle<Geom_BSplineSurface> first_u = exchanged(GeomConvert::SurfaceToBSplineSurface(first));
  check_side("horn, its tip first along u", first_u, -kOffset, Side::UFirst,
             [along_v](double u, double v, int nu, int nv) { return along_v(v, u, nv, nu); });
}

void test_offset_of_a_cone_at_its_apex() {
  // A cone of 30 degrees through a circle of 2: the unit normal is
  // cos(30) radial(u) - sin(30) z on the whole line, so the offset is the cone
  // plus kOffset times it. radial(u) is the cone's own at its circle over 2.
  const double angle = kPi / 6.0;
  const occ::handle<Geom_Surface> cone = new Geom_ConicalSurface(gp_Ax3(), angle, 2.0);
  const double apex = -2.0 / std::sin(angle);
  const auto wanted_of = [angle](const occ::handle<Geom_Surface>& basis, double at_circle) {
    return [basis, at_circle, angle](double u, double v, int nu, int nv) {
      gp_Vec want = derivative(basis, u, v, nu, nv);
      if (nv == 0) want += (kOffset * std::cos(angle) / 2.0) * derivative(basis, u, at_circle, nu, 0);
      if (nu + nv == 0) want += gp_Vec(0.0, 0.0, -kOffset * std::sin(angle));
      return want;
    };
  };
  const occ::handle<Geom_BSplineSurface> first =
      GeomConvert::SurfaceToBSplineSurface(new Geom_RectangularTrimmedSurface(cone, 0.2, 1.3, apex, 0.0));
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  first->Bounds(u1, u2, v1, v2);
  check_side("cone, its apex first", first, kOffset, Side::VFirst, wanted_of(first, v2));
  const occ::handle<Geom_BSplineSurface> raised = occ::down_cast<Geom_BSplineSurface>(first->Copy());
  raised->IncreaseDegree(raised->UDegree(), 2);
  check_side("cone of degree 2, its apex first", raised, kOffset, Side::VFirst, wanted_of(raised, v2));
  const occ::handle<Geom_BSplineSurface> last = occ::down_cast<Geom_BSplineSurface>(first->Copy());
  last->VReverse();
  last->Bounds(u1, u2, v1, v2);
  check_side("cone, its apex last", last, -kOffset, Side::VLast, wanted_of(last, v1));
}

void test_a_surface_that_is_a_line_ends() {
  // The poles do not change along u, the weights do, the same on each line:
  // the surface is one line, its derivative along u null everywhere.
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 3);
  NCollection_Array2<double> weights(1, 3, 1, 3);
  for (int i = 1; i <= 3; ++i) {
    for (int j = 1; j <= 3; ++j) {
      poles.SetValue(i, j, gp_Pnt(0.0, 0.0, j - 1.0));
      weights.SetValue(i, j, i == 2 ? 0.5 : 1.0);
    }
  }
  const occ::handle<Geom_Surface> offset = new Geom_OffsetSurface(new Geom_BezierSurface(poles, weights), kOffset);
  bool failed = false;
  try {
    (void)offset->EvalD1(0.3, 0.0);
  } catch (const Standard_Failure&) {
    failed = true;
  }
  CHECK(failed);
}

} // namespace

MITCAD_PORT_TEST("6228", test_offset_of_a_sphere_cap_at_its_pole);
MITCAD_PORT_TEST("6228", test_offset_of_a_horn_at_its_tip);
MITCAD_PORT_TEST("6228", test_offset_of_a_cone_at_its_apex);
MITCAD_PORT_TEST("6228", test_a_surface_that_is_a_line_ends);
