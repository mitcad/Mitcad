// SPDX-License-Identifier: MIT
// Port patch 6232 (mitcad#6232): the derivatives of an offset surface have
// the sign of its normal also where the last side of the surface it is
// offset from is one point and there is no osculating surface.
//
// OCCT turned the normal over there for the offset's point, as the surface
// comes to that side from below, but not for the normal's derivatives: the
// offset's part of every derivative was taken away instead of added, with no
// error. With the point on the first side they were right, but on the first
// side of U the normal itself was turned over, and the offset's point lay on
// the other side of the surface.
//
// The offset's point and every derivative up to a total order of 3 are
// checked at five points of such a side against the exact ones, by EvalD0 to
// EvalD3 and EvalDN of Geom_OffsetSurface and through GeomAdaptor_Surface, on
// - domes revolved from an arc that ends or starts on the axis: a round one
//   (the arc's centre on the axis) and a pointed one (beside it). The offset
//   is the surface revolved from the arc of the same centre and angles, its
//   radius larger by the distance. The tip is on a side of V, as U is the
//   turn;
// - a ruled Bezier surface without weights from a curve to a point, the
//   point first or last, along U or V. Its normal does not change along a
//   ruling, so the offset is the surface plus the distance times the normal
//   of the curve's point;
// - a horn without weights, S = t T + t^2 C(u), T the axis: it touches the
//   axis at its tip, so that the normal comes from a second derivative.

#include <algorithm>
#include <cstdio>
#include <functional>

#include <GeomAdaptor_Surface.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array2.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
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

// The offset's exact derivative (nu, nv) at a point of the side; (0, 0) is the
// vector to its point.
using Wanted = std::function<gp_Vec(double u, double v, int nu, int nv)>;

gp_Vec vector_to(const gp_Pnt& point) { return gp_Vec(point.XYZ()); }

gp_Vec derivative(const occ::handle<Geom_Surface>& surface, double u, double v, int nu, int nv) {
  return nu + nv == 0 ? vector_to(surface->EvalD0(u, v)) : surface->EvalDN(u, v, nu, nv);
}

double off(const gp_Vec& got, const gp_Vec& want) { return (got - want).Magnitude(); }

void check_side(const char* what, const occ::handle<Geom_Surface>& basis, double distance, Side side,
                const Wanted& wanted) {
  const occ::handle<Geom_Surface> offset = new Geom_OffsetSurface(basis, distance);
  const GeomAdaptor_Surface adaptor(offset);
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  basis->Bounds(u1, u2, v1, v2);

  double by_order = 0.0;
  double by_adaptor = 0.0;
  double together = 0.0;
  double point = 0.0;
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
    const gp_Vec there = wanted(u, v, 0, 0);
    point = std::max({point, off(vector_to(offset->EvalD0(u, v)), there),
                      off(vector_to(adaptor.EvalD0(u, v)), there), off(vector_to(d1.Point), there),
                      off(vector_to(d2.Point), there), off(vector_to(d3.Point), there)});
    together = std::max({together, off(d1.D1U, wanted(u, v, 1, 0)), off(d1.D1V, wanted(u, v, 0, 1)),
                         off(d2.D1U, wanted(u, v, 1, 0)), off(d2.D1V, wanted(u, v, 0, 1)),
                         off(d2.D2U, wanted(u, v, 2, 0)), off(d2.D2UV, wanted(u, v, 1, 1)),
                         off(d2.D2V, wanted(u, v, 0, 2)), off(d3.D1U, wanted(u, v, 1, 0)),
                         off(d3.D1V, wanted(u, v, 0, 1)), off(d3.D2U, wanted(u, v, 2, 0)),
                         off(d3.D2UV, wanted(u, v, 1, 1)), off(d3.D2V, wanted(u, v, 0, 2)),
                         off(d3.D3U, wanted(u, v, 3, 0)), off(d3.D3UUV, wanted(u, v, 2, 1)),
                         off(d3.D3UVV, wanted(u, v, 1, 2)), off(d3.D3V, wanted(u, v, 0, 3))});
  }
  std::printf("%s: the point off by at most %.3g, EvalDN %.3g, through the adaptor %.3g, EvalD1 to EvalD3 %.3g\n",
              what, point, by_order, by_adaptor, together);
  CHECK(point < kNear);
  CHECK(by_order < kNear);
  CHECK(by_adaptor < kNear);
  CHECK(together < kNear);
}

// The surface revolved about the z axis from the arc of a circle in the plane
// y = 0, its centre at x = centre, from one angle above the x axis to another.
occ::handle<Geom_Surface> revolved_arc(double centre, double radius, double from, double to) {
  const gp_Ax2 position(gp_Pnt(centre, 0.0, 0.0), gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0));
  const occ::handle<Geom_Curve> arc = new Geom_TrimmedCurve(new Geom_Circle(position, radius), from, to);
  return new Geom_SurfaceOfRevolution(arc, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)));
}

void check_dome(const char* what, double centre, double from, double to, Side tip) {
  // The normal D1U ^ D1V points away from the arc's centre.
  const occ::handle<Geom_Surface> larger = revolved_arc(centre, kRadius + kOffset, from, to);
  check_side(what, revolved_arc(centre, kRadius, from, to), kOffset, tip,
             [larger](double u, double v, int nu, int nv) { return derivative(larger, u, v, nu, nv); });
}

void test_offset_of_a_revolved_dome_at_its_tip() {
  check_dome("round dome, its tip last", 0.0, 0.7, kPi / 2.0, Side::VLast);
  check_dome("round dome, its tip first", 0.0, -kPi / 2.0, -0.7, Side::VFirst);
  // The arc meets the axis at 60 degrees: the offset has a hole at the tip.
  check_dome("pointed dome, its tip last", -kRadius / 2.0, 0.2, kPi / 3.0, Side::VLast);
  check_dome("pointed dome, its tip first", -kRadius / 2.0, -kPi / 3.0, -0.2, Side::VFirst);
}

// The derivative of the unit normal w / |w| of order 0 to 3, from the first
// two derivatives of w; its third is null.
gp_Vec normal_derivative(const gp_Vec& w, const gp_Vec& w1, const gp_Vec& w2, int order) {
  const double length = w.Magnitude();
  const gp_Vec n = w / length;
  if (order == 0) return n;
  const double length1 = w.Dot(w1) / length;
  const gp_Vec n1 = (w1 - n * length1) / length;
  if (order == 1) return n1;
  const double length2 = (w1.Dot(w1) + w.Dot(w2) - length1 * length1) / length;
  const gp_Vec n2 = (w2 - n1 * (2.0 * length1) - n * length2) / length;
  if (order == 2) return n2;
  const double length3 = (3.0 * w1.Dot(w2) - 3.0 * length1 * length2) / length;
  return (n2 * (-3.0 * length1) - n1 * (3.0 * length2) - n * length3) / length;
}

// Checks a surface whose first side of V is one point, and the same one with
// that point on each of the other sides. Each change of a side turns the
// surface's normal over: the offset by the opposite distance is the same one.
// wanted is that of the surface as given; its first parameter runs along the
// side.
void check_every_side(const char* what, const occ::handle<Geom_BezierSurface>& given, const Wanted& wanted) {
  struct Case {
    const char* where;
    Side tip;
    bool along_u;
    bool last;
  };
  const Case cases[] = {{"first along v", Side::VFirst, false, false},
                        {"last along v", Side::VLast, false, true},
                        {"first along u", Side::UFirst, true, false},
                        {"last along u", Side::ULast, true, true}};
  for (const Case& c : cases) {
    std::printf("%s, its tip ", what);
    const occ::handle<Geom_BezierSurface> surface = occ::down_cast<Geom_BezierSurface>(given->Copy());
    if (c.last) surface->VReverse();
    if (c.along_u) surface->ExchangeUV();
    check_side(c.where, surface, c.last != c.along_u ? -kOffset : kOffset, c.tip,
               [&wanted, &c](double u, double v, int nu, int nv) {
                 const int across = c.along_u ? nu : nv;
                 const gp_Vec want = wanted(c.along_u ? v : u, 0.0, c.along_u ? nv : nu, across);
                 // Across the side the parameter runs the other way.
                 return c.last && across % 2 == 1 ? want.Reversed() : want;
               });
  }
}

void test_offset_of_a_ruled_surface_to_a_point() {
  // From the origin to a curve of degree 2, along V from the origin.
  const gp_Pnt curve[3] = {gp_Pnt(1.0, 0.0, 2.0), gp_Pnt(1.0, 1.0, 2.0), gp_Pnt(0.0, 1.0, 2.0)};
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 2);
  for (int i = 0; i < 3; ++i) {
    poles.SetValue(i + 1, 1, gp_Pnt(0.0, 0.0, 0.0));
    poles.SetValue(i + 1, 2, curve[i]);
  }
  const occ::handle<Geom_BezierSurface> surface = new Geom_BezierSurface(poles);
  check_every_side("ruled to a point", surface, [&surface](double u, double v, int nu, int nv) {
    const gp_Vec want = derivative(surface, u, v, nu, nv);
    if (nv > 0) return want;
    // The normal has the direction of C' ^ C, C the curve, at V = 1.
    const gp_Vec c = vector_to(surface->EvalD0(u, 1.0));
    const gp_Vec c1 = surface->EvalDN(u, 1.0, 1, 0);
    const gp_Vec c2 = surface->EvalDN(u, 1.0, 2, 0);
    return want + kOffset * normal_derivative(c1.Crossed(c), c2.Crossed(c), c2.Crossed(c1), nu);
  });
}

void test_offset_of_a_horn_that_touches_its_axis() {
  // S = v T + v^2 C(u), T the z axis and C a curve of degree 2 in the plane
  // z = 0. D1U ^ D1V = v^2 (C' ^ T + 2 v C' ^ C).
  const gp_Pnt curve[3] = {gp_Pnt(1.0, 0.0, 1.0), gp_Pnt(1.0, 1.0, 1.0), gp_Pnt(0.0, 1.0, 1.0)};
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 3);
  for (int i = 0; i < 3; ++i) {
    poles.SetValue(i + 1, 1, gp_Pnt(0.0, 0.0, 0.0));
    poles.SetValue(i + 1, 2, gp_Pnt(0.0, 0.0, 0.5));
    poles.SetValue(i + 1, 3, curve[i]);
  }
  const occ::handle<Geom_BezierSurface> surface = new Geom_BezierSurface(poles);
  const occ::handle<Geom_Surface> offset = new Geom_OffsetSurface(surface, kOffset);
  check_every_side("horn", surface, [&surface, &offset](double u, double v, int nu, int nv) {
    // Across the side: as with the tip first along V, where nothing is turned
    // over. (There this checks nothing but the ways of asking.)
    if (nv > 0) return offset->EvalDN(u, v, nu, nv);
    const gp_Vec axis(0.0, 0.0, 1.0);
    const gp_Vec c1 = surface->EvalDN(u, v, 1, 2) * 0.5;
    const gp_Vec c2 = surface->EvalDN(u, v, 2, 2) * 0.5;
    return derivative(surface, u, v, nu, 0) +
           kOffset * normal_derivative(c1.Crossed(axis), c2.Crossed(axis), gp_Vec(0.0, 0.0, 0.0), nu);
  });
}

} // namespace

MITCAD_PORT_TEST("6232", test_offset_of_a_revolved_dome_at_its_tip);
MITCAD_PORT_TEST("6232", test_offset_of_a_ruled_surface_to_a_point);
MITCAD_PORT_TEST("6232", test_offset_of_a_horn_that_touches_its_axis);
