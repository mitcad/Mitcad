// SPDX-License-Identifier: MIT
// Port patch 2970: a rounding of a loop that a narrow notch breaks runs on
// over the notch (mitcad#2970).
//
// The body: a torus of 30 by 8 about z cut to its upper half at z = 0, a
// boss of 0.95 by 1.9 below the flat face beside the torus's seam (its side
// 0.00001 clear of the plane y = 0) and a notch, a cylinder of 0.7 and 3
// deep about (0, 38), cut into the outer rim. The flat face's outer rim is
// two edges, from the notch round to the seam and on to the notch, one
// chain; rounded with 0.8 its ball touches the flat face 0.845 inside the
// rim, under the notch (which reaches 0.7 in): the rounding runs on round
// the whole rim and the notch's walls cut it. Before the patch the walk
// along the rim stepped over the notch (steps of 5.9 mm, the notch 1.4 wide
// on the torus), its ends were kept 30 degrees past it, and the corner at
// the notch's vertex failed ("Failed to get p-curve of edge"); with the
// notch's own edge and the inner rim it failed the same way.
//
// Each result is one valid solid. What the rounding takes away is the
// section between the flat face, the torus and the ball (r = 0.8, its
// centre 0.8 above the face and 7.2 from the tube's centre) swept round z
// (Pappus), less what of it the notch had already taken (the section's
// height at each radius times the notch's arc at that radius).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kMajor  = 30.0; // the torus's centre circle
constexpr double kMinor  = 8.0;  // its tube
constexpr double kRadius = 0.8;  // the rounding
constexpr double kNotchR = 0.7;  // the notch about (0, 38)
constexpr double kNotchY = 38.0;

TopoDS_Shape body() {
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()), kMajor, kMinor).Shape();
  const TopoDS_Shape box   = BRepPrimAPI_MakeBox(gp_Pnt(-50.0, -50.0, 0.0), 100.0, 100.0, 50.0).Shape();
  const TopoDS_Shape half  = BRepAlgoAPI_Common(torus, box).Shape();
  const TopoDS_Shape notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, kNotchY, 0.0), gp::DZ()), kNotchR, 3.0).Shape();
  const TopoDS_Shape notched = BRepAlgoAPI_Cut(half, notch).Shape();
  const double       bx      = std::sqrt(kMajor * kMajor - 0.95001 * 0.95001);
  const TopoDS_Shape boss    = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(bx, 0.95001, -1.9), gp::DZ()), 0.95, 1.9).Shape();
  return BRepAlgoAPI_Fuse(notched, boss).Shape();
}

// The flat face's edges whose middle lies on the circle of radius rho
// about z (the rims), or on the notch's circle.
std::vector<TopoDS_Edge> flat_edges_at(const TopoDS_Shape& shape, double rho) {
  return port::edges_where(shape, [rho](const gp_Pnt& m) {
    return std::abs(m.Z()) < 1e-6 && std::abs(std::hypot(m.X(), m.Y()) - rho) < 1e-6;
  });
}

std::vector<TopoDS_Edge> notch_edges(const TopoDS_Shape& shape) {
  return port::edges_where(shape, [](const gp_Pnt& m) {
    return std::abs(m.Z()) < 1e-6 && std::abs(std::hypot(m.X(), m.Y() - kNotchY) - kNotchR) < 1e-6;
  });
}

// Simpson's rule of f over [a, b] with n (even) intervals.
template <typename F>
double simpson(F f, double a, double b, int n) {
  const double h   = (b - a) / n;
  double       sum = f(a) + f(b);
  for (int i = 1; i < n; ++i) {
    sum += (i % 2 == 1 ? 4.0 : 2.0) * f(a + i * h);
  }
  return sum * h / 3.0;
}

// The ball's centre's distance from z: outside (outer rim) or inside.
double centre_radius(bool outer) {
  const double d = std::sqrt((kMinor - kRadius) * (kMinor - kRadius) - kRadius * kRadius);
  return outer ? kMajor + d : kMajor - d;
}

// What rounding a whole rim takes away: the section between the face, the
// torus and the ball, from z = 0 up to the torus contact's height, swept
// round z.
double ring_taken(bool outer) {
  const double s  = outer ? 1.0 : -1.0;
  const double c  = centre_radius(outer);
  const double zt = kRadius * kMinor / (kMinor - kRadius);
  return simpson(
    [&](double z) {
      const double b  = std::sqrt(std::max(0.0, kRadius * kRadius - (z - kRadius) * (z - kRadius)));
      const double xb = c + s * b;
      const double xt = kMajor + s * std::sqrt(kMinor * kMinor - z * z);
      const double lo = outer ? xb : xt, hi = outer ? xt : xb;
      return hi > lo ? test::kPi * (hi * hi - lo * lo) : 0.0;
    },
    0.0, zt, 20000);
}

// What of the outer ring's section the notch had taken: at each radius rho
// the section's height times the notch's arc there.
double notch_overlap() {
  const double c = centre_radius(true);
  const auto   height = [c](double rho) {
    const double torus = std::sqrt(std::max(0.0, kMinor * kMinor - (rho - kMajor) * (rho - kMajor)));
    const double d     = rho - c;
    if (d >= kRadius) {
      return torus;
    }
    return std::min(torus, kRadius - std::sqrt(kRadius * kRadius - d * d));
  };
  const auto arc = [](double rho) {
    const double cosine = (rho * rho + kNotchY * kNotchY - kNotchR * kNotchR) / (2.0 * kNotchY * rho);
    return cosine >= 1.0 ? 0.0 : 2.0 * std::acos(std::max(-1.0, cosine)) * rho;
  };
  const auto   f     = [&](double rho) { return height(rho) * arc(rho); };
  const double inner = kNotchY - kNotchR, kink = c + kRadius, rim = kMajor + kMinor;
  return simpson(f, inner, kink, 20000) + simpson(f, kink, rim, 2000);
}

TopoDS_Shape checked(const TopoDS_Shape& result, const char* what) {
  const bool ok = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
  }
  CHECK(ok);
  return ok ? result : TopoDS_Shape();
}

void check_taken(const char* what, double before, const TopoDS_Shape& result, double expected) {
  if (result.IsNull()) {
    return;
  }
  const double taken = before - port::volume_of(result);
  std::printf("%s: took %.6f, expected %.6f\n", what, taken, expected);
  CHECK(std::abs(taken - expected) < 2e-3);
}

// The outer rim's two edges, and either one alone (the other is in its
// chain through the seam): the rounding runs round the rim over the notch.
void test_outer_rim_rounded_over_the_notch() {
  const TopoDS_Shape             b   = body();
  const std::vector<TopoDS_Edge> rim = flat_edges_at(b, kMajor + kMinor);
  CHECK(rim.size() == 2);
  if (rim.size() != 2) {
    return;
  }
  const double before   = port::volume_of(b);
  const double expected = ring_taken(true) - notch_overlap();
  check_taken("outer rim", before, checked(port::rounded(b, rim, kRadius), "outer rim"), expected);
  check_taken("outer rim, first edge", before, checked(port::rounded(b, {rim[0]}, kRadius), "first edge"),
              expected);
  check_taken("outer rim, second edge", before, checked(port::rounded(b, {rim[1]}, kRadius), "second edge"),
              expected);
}

// Both loops of the flat face, the notch's edge with the outer one (it lies
// under the outer rim's ball): what both rims take, and a point just
// inside the rim above the face outside.
void test_both_loops_with_the_notch() {
  const TopoDS_Shape       b     = body();
  std::vector<TopoDS_Edge> edges = flat_edges_at(b, kMajor + kMinor);
  const std::vector<TopoDS_Edge> inner = flat_edges_at(b, kMajor - kMinor);
  const std::vector<TopoDS_Edge> notch = notch_edges(b);
  CHECK(edges.size() == 2 && inner.size() == 1 && notch.size() == 1);
  if (edges.size() != 2 || inner.size() != 1 || notch.size() != 1) {
    return;
  }
  edges.push_back(notch.front());
  edges.push_back(inner.front());
  const double       before = port::volume_of(b);
  const TopoDS_Shape result = checked(port::rounded(b, edges, kRadius), "both loops");
  check_taken("both loops", before, result, ring_taken(true) - notch_overlap() + ring_taken(false));
  if (!result.IsNull()) {
    BRepClass3d_SolidClassifier probe(result, gp_Pnt(-37.9, 0.0, 0.05), 1e-7);
    CHECK(probe.State() == TopAbs_OUT);
  }
}

} // namespace

MITCAD_PORT_TEST("2970", test_outer_rim_rounded_over_the_notch);
MITCAD_PORT_TEST("2970", test_both_loops_with_the_notch);
