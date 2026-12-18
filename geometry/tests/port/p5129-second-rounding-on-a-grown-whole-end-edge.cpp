// SPDX-License-Identifier: MIT
// Port patch 5129: a second rounding on a body whose first rounding made an
// OnSame end's edge whole (port patch 5107), mitcad#5129.
//
// Port patch 5107 makes the end face's edge with the opposite face one edge
// at an ordinary OnSame end, up to the rounding's contact. Two second
// roundings that were made on the old topology (the edge split at the old
// corner vertex) then failed:
//
// - A block's top edge rounded with 2 beside a plate 2 thick (the plate
//   side's top edge now one edge from x = 20 to x = -2), then the arc where
//   the plate's side meets that rounding rounded with 3, the first rounding
//   a surface of revolution (the walked blend, port patch 0074). The corner
//   at the arc's lower end is a plate whose border has a cusp: the blend's
//   end section ends tangent to the edge along the bottom. Geom2dInt_GInter
//   reported the two border curves' common end or not as the curves' last
//   bits went (they differ by 1e-16 between the two topologies); without it
//   the end was loaded twice and the plate's system was singular. Now the
//   common end of curves meeting end to end is left out of one of them
//   (GeomPlate_BuildPlateSurface::Intersect).
// - The plate with two slotted round posts of geometry.port.4548, the two
//   inner mouths' full rounds at once. With whole floor edges each stripe
//   has one SurfData on the plate; the mouths' contacts lie on one line
//   through both posts (each walked on to the far post before the corners),
//   and the right post's stripes were taken as riders on the left post's:
//   the right mouth's two blends never met and the plate kept a strip of no
//   width there (a self-intersecting wire). A whole ride on a face that
//   goes on past the line now needs edges that face each other.
//
// Checked with OCCT alone, BRepFilletAPI_MakeFillet: the walked corner
// valid, three faces more than the body, the volume the body's and the
// revolved fill within 1e-8 (as in test_fillet_overflow.cpp); every pair
// of mouths and all four valid, one solid, 0.111272 mm3 per mouth within
// 1e-5 per mouth.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <ShapeCustom.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The edge of a shape whose middle lies nearest to p.
TopoDS_Edge edge_near(const TopoDS_Shape& shape, const gp_Pnt& p) {
  TopoDS_Edge best;
  double nearest = 1e100;
  for (const TopoDS_Edge& edge : port::edges_where(shape, [](const gp_Pnt&) { return true; })) {
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    const double d = curve->Value(0.5 * (first + last)).Distance(p);
    if (d < nearest) {
      nearest = d;
      best = edge;
    }
  }
  return best;
}

// The corner beside a rounded top edge: block x < 0 (top z = 0, 10 deep), a
// plate 2 thick on x > -5, y < 0; the block's top edge x = 0 rounded with 2;
// the rounding converted to a surface of revolution (the walked blend).
TopoDS_Shape corner_beside_a_rounded_top_edge() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-20, -5, -10), gp_Pnt(0, 20, 0)).Shape();
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-5, -20, -2), gp_Pnt(20, 0, 0)).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(block, plate).Shape(), true, true, true);
  unify.Build();
  const TopoDS_Shape body = unify.Shape();
  const TopoDS_Shape first = port::rounded(body, {edge_near(body, gp_Pnt(0, 10, 0))}, 2.0);
  CHECK(!first.IsNull());
  return first.IsNull() ? first : ShapeCustom::ConvertToRevolution(first);
}

void test_walked_corner_beside_a_rounded_top_edge() {
  const TopoDS_Shape body = corner_beside_a_rounded_top_edge();
  if (body.IsNull()) {
    return;
  }
  // The plate side's top edge: one edge from x = 20 to the first rounding's
  // contact at x = -2 (port patch 5107).
  const std::vector<TopoDS_Edge> top = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y()) < 1e-7 && std::abs(p.Z()) < 1e-7 && p.X() > -2.0 && p.X() < 20.0;
  });
  CHECK(top.size() == 1);
  // The fill between the plate's side, the first rounding and the blend's
  // torus, revolved about the first rounding's axis (as in
  // test_fillet_overflow.cpp).
  double fill = 0.0;
  const int n = 20000;
  for (int i = 0; i < n; ++i) {
    const double psi = 0.5 * kPi * (i + 0.5) / n;
    const double rho = 5.0 - 3.0 * std::cos(psi);
    fill += rho * std::asin(2.0 / rho) * (3.0 - 3.0 * std::sin(psi)) * 3.0 * std::sin(psi) * (0.5 * kPi / n);
  }
  // The arc where the plate's side meets the first rounding, about (-2, 0, -2).
  const TopoDS_Shape made =
      port::rounded(body, {edge_near(body, gp_Pnt(-2 + std::sqrt(2.0), 0, -2 + std::sqrt(2.0)))}, 3.0);
  const bool ok = port::valid(made);
  std::printf("walked corner: %s, faces %d of %d, volume %.6f (exact %.6f)\n",
              made.IsNull() ? "not built" : ok ? "valid" : "not valid",
              made.IsNull() ? -1 : port::count_of(made, TopAbs_FACE), port::count_of(body, TopAbs_FACE),
              made.IsNull() ? -1.0 : port::volume_of(made), port::volume_of(body) + fill);
  CHECK(ok);
  if (!ok) {
    return;
  }
  CHECK(port::count_of(made, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 3);
  CHECK_NEAR_TOL(port::volume_of(made), port::volume_of(body) + fill, 1e-8);
}

constexpr double kPostX[2] = {-15.0, 15.0};
constexpr double kAxisY = 25.0;
constexpr double kPostRadius = 2.5;
constexpr double kHoleRadius = 1.5;
constexpr double kFoot = 0.1;
constexpr double kHalfWidth = 0.5;

// A cylinder on the z axis moved by (x, y, z), as DRAW's pcylinder and
// ttranslate make it.
TopoDS_Shape cylinder(double radius, double height, double x, double y, double z) {
  gp_Trsf move;
  move.SetTranslation(gp_Vec(x, y, z));
  return BRepPrimAPI_MakeCylinder(radius, height).Shape().Moved(TopLoc_Location(move));
}

// The plate with its slotted posts and holes, the posts' feet rounded (as
// in geometry.port.4548).
TopoDS_Shape plate_with_slotted_posts() {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-22.0, 15.0, 0.0), 44.0, 20.0, 3.0).Shape();
  for (const double x : kPostX) {
    const TopoDS_Shape slot = BRepPrimAPI_MakeBox(gp_Pnt(x - 3.0, kAxisY - kHalfWidth, -2.5), 6.0, 1.0, 2.5).Shape();
    const TopoDS_Shape post = BRepAlgoAPI_Cut(cylinder(kPostRadius, 2.2, x, kAxisY, -2.2), slot).Shape();
    body = BRepAlgoAPI_Fuse(body, post).Shape();
  }
  for (const double x : kPostX) {
    body = BRepAlgoAPI_Cut(body, cylinder(kHoleRadius, 10.0, x, kAxisY, -5.0)).Shape();
  }
  const std::vector<TopoDS_Edge> feet = port::edges_where(body, [](const gp_Pnt& p) {
    if (std::abs(p.Z()) > 1e-7) {
      return false;
    }
    for (const double x : kPostX) {
      if (std::abs(std::hypot(p.X() - x, p.Y() - kAxisY) - kPostRadius) < 1e-6) {
        return true;
      }
    }
    return false;
  });
  CHECK(feet.size() == 4);
  return port::rounded(body, feet, kFoot);
}

// The slot's floor edges of the mouths named (post 0 or 1, side -1 toward
// the plate's middle or +1 away from it): straight edges at z = 0 on a wall,
// each one edge from the post's hole up to the foot rounding's contact on
// the plate (port patch 5107).
std::vector<TopoDS_Edge> floor_edges(const TopoDS_Shape& body, const std::vector<std::pair<int, int>>& mouths) {
  return port::edges_where(body, [&mouths](const gp_Pnt& p) {
    if (std::abs(p.Z()) > 1e-7 || std::abs(std::abs(p.Y() - kAxisY) - kHalfWidth) > 1e-7) {
      return false;
    }
    for (const auto& [post, side] : mouths) {
      const double x = kPostX[post];
      const double d = std::abs(p.X() - x);
      const int away = (p.X() - x) * x > 0.0 ? 1 : -1;
      if (away == side && d > kHoleRadius && d < kPostRadius + kFoot) {
        return true;
      }
    }
    return false;
  });
}

// The integral of sqrt(a^2 - y^2) dy from 0 to y.
double under_circle(double a, double y) {
  return 0.5 * (y * std::sqrt(std::max(a * a - y * y, 0.0)) + a * a * std::asin(std::min(y / a, 1.0)));
}

// The exact material one wall's rounding of radius r adds (as in
// geometry.port.4548).
double exact_added(double r) {
  const auto section = [r](double z) {
    const double yc = r - std::sqrt(std::max(r * r - (z + r) * (z + r), 0.0));
    const double foot = std::sqrt(std::max(kFoot * kFoot - (z + kFoot) * (z + kFoot), 0.0));
    const double outer = z <= -kFoot ? kPostRadius : kPostRadius + kFoot - foot;
    return (under_circle(outer, kHalfWidth) - under_circle(outer, kHalfWidth - yc)) -
           (under_circle(kHoleRadius, kHalfWidth) - under_circle(kHoleRadius, kHalfWidth - yc));
  };
  const auto simpson = [&section](double a, double b) {
    const int n = 20000;
    const double h = (b - a) / n;
    double sum = section(a) + section(b);
    for (int i = 1; i < n; ++i) {
      sum += (i % 2 != 0 ? 4.0 : 2.0) * section(a + i * h);
    }
    return sum * h / 3.0;
  };
  return simpson(-r, -kFoot) + simpson(-kFoot, 0.0);
}

void test_full_rounds_of_mouths_under_two_posts() {
  const TopoDS_Shape body = plate_with_slotted_posts();
  CHECK(port::valid(body));
  // Each floor edge whole from the hole to the foot rounding's contact.
  const double contact = std::sqrt((kPostRadius + kFoot) * (kPostRadius + kFoot) - kHalfWidth * kHalfWidth);
  const std::vector<TopoDS_Edge> all = floor_edges(body, {{0, -1}, {0, 1}, {1, -1}, {1, 1}});
  CHECK(all.size() == 8);
  for (const TopoDS_Edge& edge : all) {
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    const double x = curve->Value(0.5 * (first + last)).X();
    const double axis = x < 0.0 ? kPostX[0] : kPostX[1];
    const double d1 = std::abs(curve->Value(first).X() - axis), d2 = std::abs(curve->Value(last).X() - axis);
    CHECK_NEAR_TOL(std::max(d1, d2), contact, 1e-6);
  }
  const double per_mouth = 2.0 * exact_added(kHalfWidth);
  CHECK_NEAR_TOL(per_mouth, 0.111272, 1e-5);
  const double before = port::volume_of(body);
  struct Set {
    std::string name;
    std::vector<std::pair<int, int>> mouths;
  };
  const std::vector<Set> sets = {
      {"both inner mouths", {{0, -1}, {1, -1}}},
      {"both outer mouths", {{0, 1}, {1, 1}}},
      {"left inner, right outer", {{0, -1}, {1, 1}}},
      {"left outer, right inner", {{0, 1}, {1, -1}}},
      {"all four mouths", {{0, -1}, {0, 1}, {1, -1}, {1, 1}}},
  };
  for (const Set& set : sets) {
    const std::vector<TopoDS_Edge> edges = floor_edges(body, set.mouths);
    CHECK(edges.size() == 2 * set.mouths.size());
    const TopoDS_Shape made = port::rounded(body, edges, kHalfWidth);
    const bool ok = port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1;
    const double added = ok ? port::volume_of(made) - before : -1.0;
    const double exact = per_mouth * static_cast<double>(set.mouths.size());
    std::printf("%s, %zu edges: %s, added %.6f (exact %.6f)\n", set.name.c_str(), edges.size(),
                made.IsNull() ? "not built" : ok ? "valid" : "not valid", added, exact);
    CHECK(ok);
    CHECK_NEAR_TOL(added, exact, 1e-5 * static_cast<double>(set.mouths.size()));
  }
}

void test_second_rounding_on_a_grown_whole_end_edge() {
  test_walked_corner_beside_a_rounded_top_edge();
  test_full_rounds_of_mouths_under_two_posts();
}

} // namespace

MITCAD_PORT_TEST("5129", test_second_rounding_on_a_grown_whole_end_edge);
