// SPDX-License-Identifier: MIT
// Port patch 4489: at a rounding's end cut by several faces, of two
// crossings of an edge's curve equally far past the edge's ends the one
// nearer to the vertex is taken, and the point of a contact running on
// past the vertex onto a periodic face's prolonged edge is taken in the
// face's period (mitcad#4489).
//
// A plate over z = 0 with two round posts hanging under it at x = -15 and
// x = 15, y = 25 (radius 2.5, 2.2 deep), a slot 1 wide cut across each
// post from its bottom up to the plate, a hole of 1.5 through each post
// and the plate, the posts' feet (their arcs at z = 0 beside the slot)
// rounded with 0.1. A floor edge of the slot (a wall with the plate, from
// a post's outside to its hole) rounded with 0.45: at the post's outside
// the rounding is cut by the foot rounding and then by the post's side,
// and the cut crosses from the one to the other on the circle between
// them, whose arcs lie on either side of the slot. The blend prolonged
// crosses that circle on both sides of the post, each crossing as far past
// one end of the arc as the other is past its other end. Without the patch
// rounding noise chose between them, and an end that took the crossing on
// the post's far side cut the rounding across the post: in the OCCT lab
// two of the eight edges (each rounded alone) came out not valid, with
// 12.4 and 112.0 mm3 added (case 4489-slot-rounding-ends-at-round-posts).
// The rounding's contact on the plate runs on past the vertex onto the
// prolongation of the plate's edge with the foot rounding; at the left
// post that arc's range starts just after the torus's seam, and the
// contact's point on the torus came a period off: the arc was prolonged
// the long way round, the plate's boundary round the post lost it, and
// the edge at x = -13.07, y = 25.5 came out not valid (-2.06 mm3).
// (The design's full round of the slot, radius 0.5, all floor edges at
// once, is still not valid: the two walls' roundings meet along the slot's
// middle and end at one point on the foot rounding; a follow-up of
// mitcad#4489.)
//
// Checked with OCCT alone, BRepFilletAPI_MakeFillet: each of the eight
// edges alone with radius 0.3 and with 0.45, valid, one solid, the volume
// added the exact material of the rounding between the hole and the
// post's outside (its side and foot rounding), 0.020259 and 0.045168 mm3,
// within 1e-5.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopLoc_Location.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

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

// The plate with its slotted posts and holes, the posts' feet rounded.
// (Each post is slotted before it is fused to the plate: a slot cut after
// would leave its outline on the plate's underside, one face in the
// design.)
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

// The slot's floor edges: straight edges at z = 0 on a wall, from a
// post's hole to its side (each goes on in line under the foot rounding,
// a short edge the rounding takes as its tangent chain).
std::vector<TopoDS_Edge> floor_edges(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    if (std::abs(p.Z()) > 1e-7 || std::abs(std::abs(p.Y() - kAxisY) - kHalfWidth) > 1e-7) {
      return false;
    }
    for (const double x : kPostX) {
      const double d = std::abs(p.X() - x);
      if (d > kHoleRadius && d < 0.5 * (kHoleRadius + kPostRadius) + 0.3) {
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

// The exact material a floor edge's rounding of radius r adds: over the
// depth z, the corner between the wall (0.5 from the post's axis) and the
// plate outside the rounding's circle, from the hole's radius out to the
// post's side, or its foot rounding over the last 0.1.
double exact_added(double r) {
  const auto section = [r](double z) {
    const double yc = r - std::sqrt(std::max(r * r - (z + r) * (z + r), 0.0));
    const double foot = std::sqrt(std::max(kFoot * kFoot - (z + kFoot) * (z + kFoot), 0.0));
    const double outer = z <= -kFoot ? kPostRadius : kPostRadius + kFoot - foot;
    return (under_circle(outer, kHalfWidth) - under_circle(outer, kHalfWidth - yc)) -
           (under_circle(kHoleRadius, kHalfWidth) - under_circle(kHoleRadius, kHalfWidth - yc));
  };
  // Simpson's rule on each side of z = -0.1, where the outer radius has a kink.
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

void test_slot_floor_edge_rounding_ends_at_the_posts_side() {
  const TopoDS_Shape body = plate_with_slotted_posts();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_SOLID) == 1);
  CHECK_NEAR_TOL(exact_added(0.3), 0.020259, 1e-6);
  CHECK_NEAR_TOL(exact_added(0.45), 0.045168, 1e-6);
  const double before = port::volume_of(body);
  const std::vector<TopoDS_Edge> edges = floor_edges(body);
  CHECK(edges.size() == 8);
  for (const double radius : {0.3, 0.45}) {
    const double exact = exact_added(radius);
    for (const TopoDS_Edge& edge : edges) {
      double first = 0.0, last = 0.0;
      const gp_Pnt mid = BRep_Tool::Curve(edge, first, last)->Value(0.5 * (first + last));
      const TopoDS_Shape made = port::rounded(body, {edge}, radius);
      const bool ok = port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1;
      const double added = ok ? port::volume_of(made) - before : -1.0;
      std::printf("radius %.2f, the floor edge at (%.3f, %.1f): %s, added %.6f (exact %.6f)\n", radius,
                  mid.X(), mid.Y(), made.IsNull() ? "not built" : ok ? "valid" : "not valid", added, exact);
      CHECK(ok);
      CHECK_NEAR_TOL(added, exact, 1e-5);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("4489", test_slot_floor_edge_rounding_ends_at_the_posts_side);
