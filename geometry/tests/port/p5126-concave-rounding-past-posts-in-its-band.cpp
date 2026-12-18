// SPDX-License-Identifier: MIT
// Port patch 5126: the rounding of a concave edge whose contact on one face
// passes over the feet of posts standing on that face runs on straight,
// cut by the posts' walls (mitcad#5126).
//
// A floor (z = 0) and a wall (x = 0) 30 long meet in a concave edge; two
// posts of radius 1 stand on the floor with their axes at x = a (1.5 and
// 1.2, so that they come 0.5 and 0.2 from the wall), y = 10 and 20. The
// wall's foot rounded with 1 takes a band 1 wide on the floor, into which
// the posts reach. The rounding runs on straight past them and their walls
// cut it (and are cut back by it): one cylinder face more, the material
// added 30 (1 - pi/4) less what the posts already fill of the corner.
//
// The bodies a `.f3d` design stores have this (a lid open downwards whose
// top's inside corner with its long side is rounded with 1 past two posts
// hanging from its top 0.5 from the side). Before the patch the contact on
// the floor was walked round each post's foot (two spline patches per
// post), keeping the floor where a post comes nearest to the wall: less
// material, four faces more. Posts 1.5 from the wall (a = 2.5) do not reach
// the band: one face more, the whole corner filled. (Posts exactly 1 from
// the wall, a = 2, touch the contact line at a point; the result is
// invalid with and without the patch, and is left out here.)

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kLength = 30.0; // the wall's foot along y

// The floor and the wall with two posts at x = a.
TopoDS_Shape corner_with_posts(double a) {
  const TopoDS_Shape floor = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, -5.0), 20.0, kLength, 5.0).Shape();
  const TopoDS_Shape wall  = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, 0.0, -5.0), 5.0, kLength, 15.0).Shape();
  TopoDS_Shape       body  = BRepAlgoAPI_Fuse(floor, wall).Shape();
  for (const double y : {10.0, 20.0}) {
    const TopoDS_Shape post = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(a, y, 0.0), gp::DZ()), 1.0, 6.0).Shape();
    body                    = BRepAlgoAPI_Fuse(body, post).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(body, true, true, true);
  unify.Build();
  return unify.Shape();
}

// The wall's foot.
std::vector<TopoDS_Edge> foot(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.X()) < 1e-6 && std::abs(p.Z()) < 1e-6 && std::abs(p.Y() - 0.5 * kLength) < 1e-6;
  });
}

// What one post at x = a already fills of the corner a rounding of 1
// fills: the corner's height 1 - sqrt(1 - (1 - x)^2) over the post's chord
// 2 sqrt(1 - (x - a)^2), x from a - 1 up to 1 (Simpson's rule).
double post_overlap(double a) {
  const double x0 = a - 1.0;
  if (x0 >= 1.0) {
    return 0.0;
  }
  const int n   = 20000;
  double    sum = 0.0;
  for (int i = 0; i <= n; ++i) {
    const double x = x0 + (1.0 - x0) * i / n;
    const double h = 1.0 - std::sqrt(std::max(0.0, 1.0 - (1.0 - x) * (1.0 - x)));
    const double c = 2.0 * std::sqrt(std::max(0.0, 1.0 - (x - a) * (x - a)));
    const double w = (i == 0 || i == n) ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
    sum += w * h * c;
  }
  return sum * (1.0 - x0) / n / 3.0;
}

// How many faces of the shape lie on B-spline surfaces (walked patches).
int spline_faces(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == GeomAbs_BSplineSurface) {
      ++n;
    }
  }
  return n;
}

void test_rounding_runs_on_past_the_posts() {
  for (const double a : {1.5, 1.2, 2.5}) {
    const TopoDS_Shape body = corner_with_posts(a);
    CHECK(port::valid(body));
    const std::vector<TopoDS_Edge> edges = foot(body);
    CHECK(edges.size() == 1);
    if (edges.size() != 1) {
      continue;
    }
    const TopoDS_Shape result = port::rounded(body, edges, 1.0);
    CHECK(!result.IsNull());
    if (result.IsNull()) {
      continue;
    }
    const int    faces    = port::count_of(body, TopAbs_FACE);
    const double added    = port::volume_of(result) - port::volume_of(body);
    const double expected = kLength * (1.0 - 0.25 * test::kPi) - 2.0 * post_overlap(a);
    std::printf("posts at %.1f from the wall's foot rounded with 1: valid %d, faces %+d, spline faces %d, added "
                "%.7f (the rounding run on straight, cut by the posts, %.7f)\n",
                a, port::valid(result) ? 1 : 0, port::count_of(result, TopAbs_FACE) - faces, spline_faces(result),
                added, expected);
    CHECK(port::valid(result));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(port::count_of(result, TopAbs_FACE) == faces + 1);
    CHECK(spline_faces(result) == 0);
    CHECK(test::near(added, expected, 1e-4));
  }
}

MITCAD_PORT_TEST("5126", test_rounding_runs_on_past_the_posts);

} // namespace
