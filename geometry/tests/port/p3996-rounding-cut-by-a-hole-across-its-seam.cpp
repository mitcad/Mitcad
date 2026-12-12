// SPDX-License-Identifier: MIT
// Port patch 3996: an analytic rounding whose contact leaves its face over
// a hole is cut by the hole's wall up to its end, where the cut meets the
// other contact, also where the cut crosses the seam of the hole's
// cylinder (mitcad#3996).
//
// A block (x -25 to 40, y -40 to 11, z -20 to 3) with a hole of radius
// 19.5 about z through the origin. Below its ceiling z = 0 a void leaves a
// pillar whose convex vertical corner, rounded with 10 about (cx, -10)
// (cx = sqrt(29.5^2 - 10^2)), runs from the side wall x = cx at y = 0 to
// where it touches the hole's wall (at -19.8 degrees about the hole's
// axis: the pillar's side by the hole thins to nothing there). The arc
// where that rounding meets the ceiling is rounded with 3: a torus about
// the rounding's axis whose contact on the ceiling leaves the ceiling over
// the hole near the end at the hole (at +0.1 degrees), the hole's wall
// cutting the torus from there to the end. The hole's cylinder has its
// parameter 0 at -10 degrees, inside that cut, or at 180 degrees, away
// from it: the same rounding either way. Before the patch the cut across
// the seam was not made (its end, where the cut meets the contact on the
// first rounding, ends the intersection's lines and is no line's
// projection), the end was walked on the hole's wall and the rounding
// added 18.80 mm3 where the other added 20.92 in the design of the report;
// in this body 17.70 (13 faces, one of them a walked B-spline patch) where
// 19.80 is added with the seam away from the cut, and 19.80 either way
// now (12 faces, the torus the only new one).
//
// The same block made deeper (to y = 25), so that the hole's wall closes
// round above the ceiling: the wall is then one face whose own seam edge
// runs up from its edge with the ceiling, under the rounding when the
// parameter 0 lies between where the contact leaves the ceiling and the
// end. The cut then crosses the seam's prolongation below the ceiling: the
// rounding is made in two pieces, one on each side of the seam, the seam
// prolonged down to the cut on both its sides and the wall's edge with the
// ceiling under the rounding cut away. Before, the end was walked: 17.80
// added (14 faces) where 19.90 is added with the seam away from it; now
// 19.90 at -15, -10, -5 and 180 degrees (12 faces).

#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

const double kCx = std::sqrt(29.5 * 29.5 - 100.0);
const double kKx = kCx * 19.5 / 29.5;
const double kKy = -10.0 * 19.5 / 29.5;

// The block with its void below the ceiling, before the hole: the void's
// outline runs from K (where the pillar's rounding touches the hole's
// circle) through the hole's inside round to the side wall x = cx, and
// back to K along the rounding's arc. The block's back face at y = `back`.
TopoDS_Shape block_with_void(double back = 11.0) {
  const double               z0 = -21.0;
  BRepBuilderAPI_MakePolygon outline;
  for (const auto& [x, y] : std::vector<std::pair<double, double>>{
           {kKx, kKy}, {0.0, 0.0}, {0.0, 12.0}, {41.0, 12.0}, {41.0, -41.0}, {kCx, -41.0}, {kCx, 0.0}}) {
    outline.Add(gp_Pnt(x, y, z0));
  }
  const gp_Circ round(gp_Ax2(gp_Pnt(kCx, -10.0, z0), gp::DZ(), gp::DX()), 10.0);
  const TopoDS_Edge arc = BRepBuilderAPI_MakeEdge(
      GC_MakeArcOfCircle(round, gp_Pnt(kCx, 0.0, z0), gp_Pnt(kKx, kKy, z0), true).Value()).Edge();
  BRepBuilderAPI_MakeWire wire(outline.Wire());
  wire.Add(arc);
  const TopoDS_Face  face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape void_ = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 21.0)).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-25.0, -40.0, -20.0), 65.0, back + 40.0, 23.0).Shape();
  return BRepAlgoAPI_Cut(block, void_).Shape();
}

// The body with the hole, its cylinder's parameter 0 at `degrees`.
TopoDS_Shape holed(const TopoDS_Shape& block, double degrees) {
  const double       a = degrees * kPi / 180.0;
  const gp_Ax2       axis(gp_Pnt(0.0, 0.0, -30.0), gp::DZ(), gp_Dir(std::cos(a), std::sin(a), 0.0));
  const TopoDS_Shape cut = BRepAlgoAPI_Cut(block, BRepPrimAPI_MakeCylinder(axis, 19.5, 40.0).Shape()).Shape();
  ShapeUpgrade_UnifySameDomain unify(cut);
  unify.Build();
  return unify.Shape();
}

// The arc where the pillar's rounding meets the ceiling: its midpoint lies
// on the rounding's circle, on the pillar's side of the side wall x = cx
// (the side wall's edge with the ceiling, from y = -40 to 0, has its
// midpoint (cx, -20) on that circle too).
std::vector<TopoDS_Edge> ceiling_arc(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z()) < 1e-6 && p.X() < kCx - 1.0 &&
           std::abs(std::hypot(p.X() - kCx, p.Y() + 10.0) - 10.0) < 1e-6;
  });
}

int faces_of_type(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  int n = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == type) {
      ++n;
    }
  }
  return n;
}

// The arc rounded with 3 on the body whose hole has its parameter 0 at
// `degrees`: the volume added, or a negative value where it failed.
double added(const TopoDS_Shape& block, double degrees, int& faces, int& tori, int& splines) {
  const TopoDS_Shape             body = holed(block, degrees);
  const std::vector<TopoDS_Edge> arc  = ceiling_arc(body);
  CHECK(arc.size() == 1);
  if (arc.size() != 1) {
    return -1.0;
  }
  const TopoDS_Shape result = port::rounded(body, arc, 3.0);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return -1.0;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  faces         = port::count_of(result, TopAbs_FACE);
  tori          = faces_of_type(result, GeomAbs_Torus);
  splines       = faces_of_type(result, GeomAbs_BSplineSurface);
  const double v = port::volume_of(result) - port::volume_of(body);
  std::printf("the hole's seam at %g degrees: valid %d, %d faces (body %d), %d tori, %d B-spline faces, %.6f "
              "added\n",
              degrees, port::valid(result) ? 1 : 0, faces, port::count_of(body, TopAbs_FACE), tori, splines, v);
  return v;
}

void test_cut_across_the_seam_is_the_cut_away_from_it() {
  const TopoDS_Shape block = block_with_void();
  int                faces_in = 0, tori_in = 0, splines_in = 0;
  int                faces_away = 0, tori_away = 0, splines_away = 0;
  const double       in_cut = added(block, -10.0, faces_in, tori_in, splines_in);
  const double       away   = added(block, 180.0, faces_away, tori_away, splines_away);
  CHECK(in_cut > 0.0 && away > 0.0);
  // One torus over the whole arc, cut by the hole at its end; no walked
  // patch at the end where the seam lies under the cut.
  CHECK(tori_in == 1 && tori_away == 1);
  CHECK(splines_in == 0 && splines_away == 0);
  CHECK(faces_in == faces_away);
  // (The same rounding: before the patch the end on the hole's wall was
  // walked and added about a tenth less.)
  CHECK(std::abs(in_cut - away) < 1e-4);
  CHECK(test::near(away, 19.80, 1e-2));
}

// Whether the hole's wall in `body` has an edge of its own seam (an edge
// closed on the wall's face).
bool wall_has_seam_edge(const TopoDS_Shape& body) {
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Cylinder) {
      continue;
    }
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      if (BRep_Tool::IsClosed(TopoDS::Edge(e.Current()), face)) {
        return true;
      }
    }
  }
  return false;
}

void test_cut_across_the_walls_own_seam_is_the_cut_away_from_it() {
  const TopoDS_Shape block = block_with_void(25.0);
  CHECK(wall_has_seam_edge(holed(block, -10.0)));
  int          faces_away = 0, tori_away = 0, splines_away = 0;
  const double away = added(block, 180.0, faces_away, tori_away, splines_away);
  CHECK(test::near(away, 19.90, 1e-2));
  CHECK(tori_away == 1 && splines_away == 0);
  for (const double degrees : {-15.0, -10.0, -5.0}) {
    int          faces = 0, tori = 0, splines = 0;
    const double under = added(block, degrees, faces, tori, splines);
    // (The seam's edge runs up from under the rounding: the same rounding,
    // in two pieces of the one torus, no walked patch.)
    CHECK(tori == 1 && splines == 0);
    CHECK(faces == faces_away);
    CHECK(std::abs(under - away) < 1e-4);
  }
}

MITCAD_PORT_TEST("3996", test_cut_across_the_seam_is_the_cut_away_from_it);
MITCAD_PORT_TEST("3996", test_cut_across_the_walls_own_seam_is_the_cut_away_from_it);

} // namespace
