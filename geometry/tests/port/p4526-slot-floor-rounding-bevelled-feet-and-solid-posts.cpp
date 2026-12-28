// SPDX-License-Identifier: MIT
// Port patch 4526: at a rounding's end whose contact runs on past the
// vertex onto the prolongation of an edge (the OnSame state, cut by several
// faces in PerformIntersectionAtEnd), the edge's piece from the vertex to
// the contact is a curve of its own and the spine's edge is cut at the
// vertex, and the contact's point on the edge's curve is the one
// IntersUpdateOnSame found (mitcad#4526, a follow-up of mitcad#4489).
//
// mitcad#4489's plate over z = 0 with two round posts hanging under it at
// x = -15 and x = 15, y = 25 (radius 2.5, 2.2 deep), a slot 1 wide cut
// across each post from its bottom up to the plate, in three variants:
// - the posts' feet bevelled 0.1 by 0.1 (a cone), a hole of 1.5 through
//   each post and the plate: some floor edges came out not valid (at 0.2,
//   0.3 and 0.45, with 0.4 to 4.4 mm3 added). The foot's circle lies on the
//   plate, which the rounding touches along its contact: it crosses the
//   blend tangentially there, on both sides of the post, each crossing as
//   far past one end of the foot's arc as the other is past its other end.
//   Rounding noise lost the crossing at the contact, the one on the post's
//   far side was taken, and the arc was prolonged from the vertex round
//   the post;
// - solid posts with their feet rounded with 0.1 (a torus), and
// - solid posts with their feet bevelled: each floor edge runs right
//   through the post, and both ends of its rounding prolong the same foot
//   arc on the plate. The arc kept the prolongation at one end only and the
//   floor edges stayed in the plate's face: not valid at every radius.
//
// Checked with OCCT alone, BRepFilletAPI_MakeFillet: each floor edge alone
// with radius 0.2, 0.3 and 0.45 (solid posts with 0.45 alone), valid, one
// solid, the volume added the exact material of the rounding (between the hole or the post's other
// side and the post's outside, its side and foot), within 1e-5.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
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

struct Variant {
  const char* name;
  bool bevelled; // the foot a cone 0.1 by 0.1, else rounded with 0.1
  bool hole;     // a hole through post and plate, else a solid post
};

// A shape moved by (x, y, z), as DRAW's ttranslate moves it.
TopoDS_Shape moved(const TopoDS_Shape& shape, double x, double y, double z) {
  gp_Trsf move;
  move.SetTranslation(gp_Vec(x, y, z));
  return shape.Moved(TopLoc_Location(move));
}

// The plate with its slotted posts (each post slotted before it is fused to
// the plate, as in mitcad#4489's test), the feet bevelled or rounded.
TopoDS_Shape plate_with_slotted_posts(const Variant& variant) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-22.0, 15.0, 0.0), 44.0, 20.0, 3.0).Shape();
  for (const double x : kPostX) {
    TopoDS_Shape post = moved(BRepPrimAPI_MakeCylinder(kPostRadius, 2.2).Shape(), x, kAxisY, -2.2);
    if (variant.bevelled) {
      const TopoDS_Shape foot =
          moved(BRepPrimAPI_MakeCone(kPostRadius, kPostRadius + kFoot, kFoot).Shape(), x, kAxisY, -kFoot);
      post = BRepAlgoAPI_Fuse(post, foot).Shape();
    }
    const TopoDS_Shape slot = BRepPrimAPI_MakeBox(gp_Pnt(x - 3.0, kAxisY - kHalfWidth, -2.5), 6.0, 1.0, 2.5).Shape();
    body = BRepAlgoAPI_Fuse(body, BRepAlgoAPI_Cut(post, slot).Shape()).Shape();
  }
  if (variant.hole) {
    for (const double x : kPostX) {
      body = BRepAlgoAPI_Cut(body, moved(BRepPrimAPI_MakeCylinder(kHoleRadius, 10.0).Shape(), x, kAxisY, -5.0))
                 .Shape();
    }
  }
  if (variant.bevelled) {
    return body;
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

// The slot's floor edges: straight edges at z = 0 on a wall, from a post's
// hole to its side, or through a solid post from side to side (each goes on
// in line under the foot, a short edge the rounding takes as its tangent
// chain).
std::vector<TopoDS_Edge> floor_edges(const TopoDS_Shape& body, const Variant& variant) {
  return port::edges_where(body, [&variant](const gp_Pnt& p) {
    if (std::abs(p.Z()) > 1e-7 || std::abs(std::abs(p.Y() - kAxisY) - kHalfWidth) > 1e-7) {
      return false;
    }
    for (const double x : kPostX) {
      const double d = std::abs(p.X() - x);
      if (variant.hole ? d > kHoleRadius && d < 0.5 * (kHoleRadius + kPostRadius) + 0.3 : d < 0.1) {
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
// plate outside the rounding's circle, out to the post's side or its foot
// over the last 0.1, from the hole's radius or from the post's other side.
double exact_added(const Variant& variant, double r) {
  const auto section = [&variant, r](double z) {
    const double yc = r - std::sqrt(std::max(r * r - (z + r) * (z + r), 0.0));
    double outer = kPostRadius;
    if (z > -kFoot) {
      outer = variant.bevelled
                  ? kPostRadius + kFoot + z
                  : kPostRadius + kFoot - std::sqrt(std::max(kFoot * kFoot - (z + kFoot) * (z + kFoot), 0.0));
    }
    const double side = under_circle(outer, kHalfWidth) - under_circle(outer, kHalfWidth - yc);
    if (!variant.hole) {
      return 2.0 * side;
    }
    return side - (under_circle(kHoleRadius, kHalfWidth) - under_circle(kHoleRadius, kHalfWidth - yc));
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

void test_slot_floor_roundings_with_bevelled_feet_and_through_solid_posts() {
  const Variant variants[] = {
      {"bevelled feet, holes", true, true},
      {"rounded feet, solid posts", false, false},
      {"bevelled feet, solid posts", true, false},
  };
  // (What exact_added gives at 0.2, 0.3 and 0.45: 0.009339, 0.020710 and
  // 0.045949 with bevelled feet and holes; on solid posts at 0.45 0.215770
  // with rounded feet and 0.217333 with bevelled ones.)
  for (const Variant& variant : variants) {
    const TopoDS_Shape body = plate_with_slotted_posts(variant);
    CHECK(port::valid(body));
    CHECK(port::count_of(body, TopAbs_SOLID) == 1);
    const double before = port::volume_of(body);
    const std::vector<TopoDS_Edge> edges = floor_edges(body, variant);
    CHECK(edges.size() == (variant.hole ? 8u : 4u));
    // With holes rounding noise chose which edges failed: three radii are
    // samples of it. The solid posts failed at every radius alike.
    const std::vector<double> radii = variant.hole ? std::vector<double>{0.2, 0.3, 0.45} : std::vector<double>{0.45};
    for (const double radius : radii) {
      const double exact = exact_added(variant, radius);
      for (const TopoDS_Edge& edge : edges) {
        double first = 0.0, last = 0.0;
        const gp_Pnt mid = BRep_Tool::Curve(edge, first, last)->Value(0.5 * (first + last));
        const TopoDS_Shape made = port::rounded(body, {edge}, radius);
        const bool ok = port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1;
        const double added = ok ? port::volume_of(made) - before : -1.0;
        std::printf("%s, radius %.2f, the floor edge at (%.3f, %.1f): %s, added %.6f (exact %.6f)\n", variant.name,
                    radius, mid.X(), mid.Y(), made.IsNull() ? "not built" : ok ? "valid" : "not valid", added, exact);
        CHECK(ok);
        CHECK_NEAR_TOL(added, exact, 1e-5);
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("4526", test_slot_floor_roundings_with_bevelled_feet_and_through_solid_posts);
