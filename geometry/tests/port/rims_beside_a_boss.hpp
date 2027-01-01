// SPDX-License-Identifier: MIT
#pragma once

// The bodies of port tests 8295 and 8302: the strip of port test 7758 (x from -20 to
// 20, y from -9 to 0, 12 high) on a floor 3 high, its wall beyond the boss turned
// inwards by w about (2, 0): the outline (-20, -9), (20, -9), (20, -18 tan w), (2, 0),
// (-20, 0); turned by more than 0.46 (tan w = 9 / 18) the wall ends on y = -9 instead,
// at (2 + 9 / tan w, -9). A boss of radius 9 about (0, 8), 20 high. The rim beyond the boss is
// rounded first, the rim on the straight wall with 1.5 after it. That one passes the
// boss's foot and ends on the first one.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace port {
namespace boss_rims {

inline constexpr double kPi     = 3.14159265358979323846;
inline constexpr double kEnd    = 20.0; // half the strip's length
inline constexpr double kWide   = 9.0;  // its width
inline constexpr double kTop    = 12.0; // its height
inline constexpr double kBoss   = 9.0;  // the boss's radius
inline constexpr double kCentre = 8.0;  // and its axis's distance from the rim
inline constexpr double kHigh   = 20.0; // the boss's height
inline constexpr double kSecond = 1.5;  // the second rounding

inline TopoDS_Shape joined(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse join(a, b);
  if (!join.IsDone() || join.HasErrors()) {
    return TopoDS_Shape();
  }
  join.SimplifyResult(true, true);
  return join.Shape();
}

// The body with the wall beyond the boss, at x * side > 0, turned by `turn`, and the
// boss's seam `degrees` past the foot's middle towards that wall. `taper`: what the
// boss's radius grows for each mm down, 9 at the strip's top.
inline TopoDS_Shape strip_with_boss(double turn, double degrees, double side, double taper) {
  BRepBuilderAPI_MakePolygon border;
  border.Add(gp_Pnt(-kEnd * side, -kWide, 0));
  // (Turned by more than 0.46 the wall leaves the strip by its long side.)
  const double falls = (kEnd - 2.0) * std::tan(turn);
  if (falls < kWide) {
    border.Add(gp_Pnt(kEnd * side, -kWide, 0));
    border.Add(gp_Pnt(kEnd * side, -falls, 0));
  } else {
    border.Add(gp_Pnt((2.0 + kWide / std::tan(turn)) * side, -kWide, 0));
  }
  border.Add(gp_Pnt(2.0 * side, 0, 0));
  border.Add(gp_Pnt(-kEnd * side, 0, 0));
  border.Close();
  const TopoDS_Shape strip = BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(border.Wire()).Face(), gp_Vec(0, 0, kTop)).Shape();
  const TopoDS_Shape floor = BRepPrimAPI_MakeBox(gp_Pnt(-kEnd, -9, 0), gp_Pnt(kEnd, 20, 3)).Shape();
  const double       at    = degrees / 180.0 * kPi;
  const gp_Ax2       axes(gp_Pnt(0, kCentre, 0), gp_Dir(0, 0, 1), gp_Dir(side * std::sin(at), -std::cos(at), 0));
  const TopoDS_Shape boss =
    taper == 0.0
      ? BRepPrimAPI_MakeCylinder(axes, kBoss, kHigh).Shape()
      : BRepPrimAPI_MakeCone(axes, kBoss + taper * kTop, kBoss - taper * (kHigh - kTop), kHigh).Shape();
  const TopoDS_Shape web = joined(strip, floor);
  return web.IsNull() ? web : joined(web, boss);
}

// The rim on the side of x that `on` has the sign of.
inline std::vector<TopoDS_Edge> rim_on(const TopoDS_Shape& shape, double on) {
  return port::edges_where(shape, [on](const gp_Pnt& p) {
    return std::abs(p.Z() - kTop) < 1e-6 && p.Y() <= 1e-6 && p.Y() > -8.0 && p.X() * on > 5.0 &&
           std::abs(p.X()) < kEnd - 1e-3;
  });
}

inline double depth(double radius, double past) {
  return past <= 0.0 ? 0.0 : radius - std::sqrt(std::max(0.0, radius * radius - past * past));
}

// What the two roundings take, over the strip's top outside the boss: the integral of
// the deeper of the two, each c(e) = r - sqrt(r^2 - e^2) deep at the distance e past
// its contact, the first from the middle of its own foot on. A boss that widens
// downwards by `taper` for each mm covers a place from a depth on.
inline double taken_by_both(double turn, double first_size, double taper = 0.0) {
  constexpr int along = 6000, across = 240;
  const double  sine = std::sin(turn), cosine = std::cos(turn);
  double        sum = 0.0;
  for (int i = 0; i < along; ++i) {
    const double x      = -kEnd + 2.0 * kEnd * (i + 0.5) / along;
    const double wall   = x < 2.0 ? 0.0 : -(x - 2.0) * sine / cosine;
    const double foot   = std::abs(x) < kBoss ? kCentre - std::sqrt(kBoss * kBoss - x * x) : wall;
    const double top    = std::min(wall, foot);
    const double bottom = std::max(-kWide, std::min(-kSecond, -(x - 2.0) * sine / cosine - first_size / cosine));
    for (int j = 0; j < across && top > bottom; ++j) {
      // (y = bottom + (top - bottom) sin a, smooth at the wall.)
      const double a    = (j + 0.5) * 0.5 * kPi / across;
      const double y    = bottom + (top - bottom) * std::sin(a);
      double       deep = depth(kSecond, kSecond + y);
      if (x * cosine - (y - kCentre) * sine > 0.0) {
        deep = std::max(deep, depth(first_size, first_size + (x - 2.0) * sine + y * cosine));
      }
      if (taper > 0.0) {
        deep = std::min(deep, std::max(0.0, std::hypot(x, y - kCentre) - kBoss) / taper);
      }
      sum += deep * (top - bottom) * std::cos(a) * 0.5 * kPi / across * 2.0 * kEnd / along;
    }
  }
  return sum;
}

// The two roundings, one after the other; `wanted` is what they take. A refusal of
// the second one passes unless `made`; a wrong body never does.
inline void check_rims(const TopoDS_Shape& body, const char* what, double side, double first_size, double wanted, bool made) {
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> rim = rim_on(body, side);
  CHECK(rim.size() == 1);
  const TopoDS_Shape first = port::rounded(body, rim, first_size);
  std::printf("%s, side %.0f, %.2f first, %.2f after it: the first one %s\n", what, side, first_size, kSecond,
              first.IsNull() ? "refused" : port::valid(first) ? "valid" : "not valid");
  CHECK(port::valid(first));
  if (first.IsNull()) {
    return;
  }
  const double                   between = port::volume_of(first);
  const std::vector<TopoDS_Edge> other   = rim_on(first, -side);
  CHECK(other.size() == 1);
  const TopoDS_Shape second = port::rounded(first, other, kSecond);
  if (second.IsNull()) {
    std::printf("%s, side %.0f, %.2f first: refused\n", what, side, first_size);
    CHECK(!made);
    return;
  }
  const double taken = port::volume_of(body) - port::volume_of(second);
  std::printf("%s, side %.0f, %.2f first: %s, %.6f of %.6f taken, %d faces after %d, tolerance %.6f\n", what, side,
              first_size, port::valid(second) ? "valid" : "not valid", taken, wanted, port::count_of(second, TopAbs_FACE),
              port::count_of(first, TopAbs_FACE), port::max_tolerance(second));
  CHECK(port::valid(second));
  CHECK(port::count_of(second, TopAbs_SOLID) == 1);
  CHECK(std::abs(taken - wanted) <= 2e-3);
  // The input as it was.
  CHECK(std::abs(port::volume_of(first) - between) <= 1e-9 * between);
}

inline void check_turned(double turn, double first_size, double degrees, bool made, double side = 1.0, double taper = 0.0) {
  char what[80];
  std::snprintf(what, sizeof what, "w %.5f, seam at %.5f, taper %.2f", turn, degrees, taper);
  check_rims(strip_with_boss(turn, degrees, side, taper), what, side, first_size, taken_by_both(turn, first_size, taper), made);
}

} // namespace boss_rims
} // namespace port
