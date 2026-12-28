// SPDX-License-Identifier: MIT
// Port patch 5029: a concave rounding whose chain ends in an arc of a
// pocket's corner tighter than the ball runs on straight through it
// (mitcad#5029).
//
// A block (20 x 34 x 16) with a pocket open to -x, -y and the top, its
// floor at z = 1.6 and its walls x = 14.4 and y = 28 meeting in a concave
// cylinder K of radius 2 about the axis x = 12.4, y = 26. A cap 3 high
// stands on the floor in that corner: a quarter disc of radius 2 filling
// it and a strip 2 by 1 along the wall x = 14.4 (y 25 to 26). The cap's
// top edges along the wall (a line of 1) and along K (a quarter arc) are
// one tangent chain, rounded with R above 2:
//
// - no ball of R touches K (its centre would run round K's axis at a
//   radius of 2 - R < 0);
// - the contact on the cap's top would lie R from the wall, past the cap's
//   far edge 2 away: the ball rides on that edge (x = 12.4, z = 4.6), its
//   centre R from the wall and sqrt(R^2 - (R - 2)^2) above the top, and
//   the cap's top is taken away;
// - past the line's end the same cylinder runs on straight over the arc,
//   cut by K, up to the arc's far end, where the cut meets the cap's edge.
//
// The bodies a `.f3d` design stores have this (two such corners of a lid,
// R 2.5: 5.350 mm3 added, 2 faces, 4 edges and 2 vertices more). Before
// the patch the walk went on round the arc and the corner at its far end
// failed. (At exactly R = 3, the cap's height, the ride on the cap's edge
// found no start, as on a ledge of the strip's size without the corner:
// port patch 5081, whose test rounds this cap with 3.0.)

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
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

constexpr double kTop  = 4.6;  // the cap's top
constexpr double kRk   = 2.0;  // the corner's radius
constexpr double kAxX  = 12.4; // the corner's axis
constexpr double kAxY  = 26.0;
constexpr double kWall = 14.4; // the wall the strip stands against
constexpr double kLen  = 1.0;  // the strip's length along it

// The block with the pocket and the cap in its corner.
TopoDS_Shape pocket_with_cap() {
  const TopoDS_Shape block  = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 20.0, 34.0, 16.0).Shape();
  const TopoDS_Shape pocket = BRepPrimAPI_MakeBox(gp_Pnt(-1.0, -1.0, 1.6), 15.4, 29.0, 16.0).Shape();
  // (The pocket's vertical edge at the corner rounded with the corner's radius.)
  const std::vector<TopoDS_Edge> corner = port::edges_where(pocket, [](const gp_Pnt& p) {
    return std::abs(p.X() - kWall) < 1e-6 && std::abs(p.Y() - 28.0) < 1e-6;
  });
  CHECK(corner.size() == 1);
  const TopoDS_Shape rounded_pocket = port::rounded(pocket, corner, kRk);
  CHECK(!rounded_pocket.IsNull());
  if (rounded_pocket.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape body = BRepAlgoAPI_Cut(block, rounded_pocket).Shape();
  const TopoDS_Shape disc =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(kAxX, kAxY, 1.6), gp::DZ()), kRk, kTop - 1.6).Shape();
  const TopoDS_Shape quarter_box =
    BRepPrimAPI_MakeBox(gp_Pnt(kAxX, kAxY, 1.6), kRk, kRk, kTop - 1.6).Shape();
  const TopoDS_Shape quarter = BRepAlgoAPI_Common(disc, quarter_box).Shape();
  const TopoDS_Shape strip =
    BRepPrimAPI_MakeBox(gp_Pnt(kAxX, kAxY - kLen, 1.6), kWall - kAxX, kLen, kTop - 1.6).Shape();
  const TopoDS_Shape cap   = BRepAlgoAPI_Fuse(quarter, strip).Shape();
  const TopoDS_Shape fused = BRepAlgoAPI_Fuse(body, cap).Shape();
  ShapeUpgrade_UnifySameDomain unify(fused, true, true, true);
  unify.Build();
  return unify.Shape();
}

// The cap's top edges along the wall and along the corner.
std::vector<TopoDS_Edge> chain(const TopoDS_Shape& body) {
  const double d = kRk * std::sqrt(0.5);
  return port::edges_where(body, [d](const gp_Pnt& p) {
    const bool line = std::abs(p.X() - kWall) < 1e-6 && std::abs(p.Y() - (kAxY - 0.5 * kLen)) < 1e-6;
    const bool arc  = std::abs(p.X() - (kAxX + d)) < 1e-6 && std::abs(p.Y() - (kAxY + d)) < 1e-6;
    return std::abs(p.Z() - kTop) < 1e-6 && (line || arc);
  });
}

// Whether a planar face of the shape lies in the cap's top plane.
bool top_left(const TopoDS_Shape& shape) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Plane && surface.Plane().Axis().Direction().IsParallel(gp::DZ(), 1e-9) &&
        std::abs(surface.Plane().Location().Z() - kTop) < 1e-6) {
      return true;
    }
  }
  return false;
}

// The material the rounding of radius r adds: the section between the cap's
// top, the wall (or K) and the cylinder of radius r about the line 2 - r past
// the cap's far edge, along the strip and over the quarter disc.
double added_volume(double r) {
  const double width = kWall - kAxX; // the cap's width across, 2
  const double tc    = r - width;    // the far edge from the cylinder's axis, across
  const double h     = std::sqrt(r * r - tc * tc);
  const auto   prim  = [r, h](double t) {
    return h * t - (0.5 * t * std::sqrt(std::max(0.0, r * r - t * t)) + 0.5 * r * r * std::asin(std::min(1.0, t / r)));
  };
  const auto section = [&](double t_end) { return t_end <= tc ? 0.0 : prim(std::min(t_end, r)) - prim(tc); };
  const int  n       = 20000; // Simpson's rule over the quarter disc
  double     sum     = 0.0;
  for (int i = 0; i <= n; ++i) {
    const double y = kRk * i / n;
    const double w = (i == 0 || i == n) ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
    sum += w * section(tc + std::sqrt(std::max(0.0, kRk * kRk - y * y)) * width / kRk);
  }
  return section(r) * kLen + sum * (kRk / n) / 3.0;
}

void test_cap_rounded_through_the_corner() {
  const TopoDS_Shape body = pocket_with_cap();
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> edges = chain(body);
  CHECK(edges.size() == 2);
  if (edges.size() != 2) {
    return;
  }
  const int faces    = port::count_of(body, TopAbs_FACE);
  const int edges_n  = port::count_of(body, TopAbs_EDGE);
  const int vertices = port::count_of(body, TopAbs_VERTEX);
  // Next to the corner's radius 2, and above the cap's height 3 (at 3.0 port
  // patch 5081's test).
  for (const double r : {2.2, 3.5}) {
    const TopoDS_Shape result = port::rounded(body, edges, r);
    CHECK(!result.IsNull());
    if (result.IsNull()) {
      continue;
    }
    const double added    = port::volume_of(result) - port::volume_of(body);
    const double expected = added_volume(r);
    std::printf("the cap's top rounded with %.1f: valid %d, faces %+d, edges %+d, vertices %+d, added %.7f (the "
                "cylinder run on through the corner %.7f)\n",
                r, port::valid(result) ? 1 : 0, port::count_of(result, TopAbs_FACE) - faces,
                port::count_of(result, TopAbs_EDGE) - edges_n, port::count_of(result, TopAbs_VERTEX) - vertices, added,
                expected);
    CHECK(port::valid(result));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    // The cap's top gone, a piece along the line and one over the corner.
    // (The edge between the wall and the strip's end face, where that face
    // grows up to the rounding, is one edge from the floor up to the
    // rounding, as in the file's bodies: port patch 5082, the end of a ride
    // as at a ledge without the corner.)
    CHECK(port::count_of(result, TopAbs_FACE) == faces + 1);
    CHECK(port::count_of(result, TopAbs_EDGE) == edges_n + 2);
    CHECK(port::count_of(result, TopAbs_VERTEX) == vertices + 1);
    CHECK(!top_left(result));
    CHECK(test::near(added, expected, 1e-4));
  }
}

MITCAD_PORT_TEST("5029", test_cap_rounded_through_the_corner);

} // namespace
