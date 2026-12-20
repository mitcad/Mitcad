// SPDX-License-Identifier: MIT
// Port patch 4931: a rounding whose end lies past a step narrower than its
// reach rolls on past the step and ends on the faces beyond it
// (mitcad#4931). A tab's end face is rounded round its outline; the outline's
// upright edges end where the tab stands on a step, and the tab's side wall
// goes on down past the step to the bottom. Beside the tab the step's top is
// only a sliver: its edge with the wall ends a quarter of the ball's reach
// from the vertex, where the step's outline leaves the wall along a diagonal
// face. The contact on the wall runs on down past the step to the bottom.
// The rounding then rolls on down the wall, cut by the step's top, the
// diagonal face (grown up to it) and the bottom, as the `.f3d` designs store
// it; the general cut at the end (PerformIntersectionAtEnd) found the same
// faces but left the bottom's piece degenerate, an open shell.
//
// The body: a tab x 0..3, y 9.25..12.75 on a step 2 high (its top z = -3,
// the bottom z = -5). The tab's walls rise to z = -1.871, arcs of 0.5 over
// its long top edges run on into a groove of radius 1.75 about y = 11,
// z = 0, so that the end face's outline is one chain of five edges. On the
// side y = 9.25 the step's outline leaves the tab's wall at x = 2.75 along
// the diagonal x + y = 12 (to (3.25, 8.75)); on the side y = 12.75 the
// step's edge is chamfered (from x = 2.6 at z = -3 to x = 2 at z = -3.6).
// The end face's five edges rounded with 1: the cylinder about (2, 10.25)
// goes down to the bottom, the step's top and the diagonal face meet it at
// x = 2.5710 (the circle's crossing with x + y = 12); the cylinder about
// (2, 11.75) ends where the chamfer cuts it, at z = -3.6.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Plane.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kR   = 1.0;                // the rounding's radius
constexpr double kTop = -1.87082869338697; // where the tab's walls end

TopoDS_Shape prism(BRepBuilderAPI_MakePolygon& outline, const gp_Vec& along) {
  outline.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), along).Shape();
}

// The tab: a prism along x of its profile in the plane x = 0.
TopoDS_Shape tab() {
  const double a = 2.15982729701117; // the top arcs' angle from the walls
  const gp_Pnt w1(0.0, 9.25, kTop), w2(0.0, 12.75, kTop);
  const gp_Pnt t1(0.0, 9.75, kTop + 0.5), t2(0.0, 12.25, kTop + 0.5);
  const gp_Pnt g1(0.0, 9.75 - 0.5 * std::cos(a), kTop + 0.5 * std::sin(a));
  const gp_Pnt g2(0.0, 12.25 + 0.5 * std::cos(a), kTop + 0.5 * std::sin(a));
  const double rg = std::hypot(g1.Y() - 11.0, g1.Z()); // the groove's radius, 1.75
  const gp_Pnt gm(0.0, 11.0, -rg);
  const gp_Pnt b1(0.0, 9.25, -5.0), b2(0.0, 12.75, -5.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(b1, w1).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(w1, t1, g1).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(g1, gm, g2).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(g2, t2, w2).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(w2, b2).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(b2, b1).Edge());
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(), gp_Vec(3.0, 0.0, 0.0)).Shape();
}

// The tab on its step.
TopoDS_Shape tab_on_step() {
  BRepBuilderAPI_MakePolygon low;
  low.Add(gp_Pnt(2.75, 9.25, -5.0));
  low.Add(gp_Pnt(3.25, 8.75, -5.0));
  low.Add(gp_Pnt(6.0, 8.75, -5.0));
  low.Add(gp_Pnt(6.0, 12.75, -5.0));
  low.Add(gp_Pnt(2.75, 12.75, -5.0));
  BRepBuilderAPI_MakePolygon high;
  high.Add(gp_Pnt(2.0, 12.75, -5.0));
  high.Add(gp_Pnt(6.0, 12.75, -5.0));
  high.Add(gp_Pnt(6.0, 12.75, -3.0));
  high.Add(gp_Pnt(2.6, 12.75, -3.0));
  high.Add(gp_Pnt(2.0, 12.75, -3.6));
  const TopoDS_Shape step_low  = prism(low, gp_Vec(0.0, 0.0, 2.0));
  const TopoDS_Shape step_high = prism(high, gp_Vec(0.0, 3.25, 0.0));
  const TopoDS_Shape fused     = BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(step_low, step_high).Shape(), tab()).Shape();
  ShapeUpgrade_UnifySameDomain unify(fused, true, true, false);
  unify.Build();
  return unify.Shape();
}

occ::handle<Geom_Surface> basis_of(const TopoDS_Face& face) {
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
        occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  return surface;
}

struct Box {
  double x0, y0, z0, x1, y1, z1;
};

Box box_of(const TopoDS_Shape& shape) {
  Bnd_Box b;
  BRepBndLib::AddOptimal(shape, b, false, false);
  Box r{};
  b.Get(r.x0, r.y0, r.z0, r.x1, r.y1, r.z1);
  return r;
}

// The lowest z of the result's cylinder of radius kR about the upright axis
// through (cx, cy).
double cylinder_low(const TopoDS_Shape& shape, double cx, double cy) {
  double low = std::numeric_limits<double>::infinity();
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face                      face = TopoDS::Face(f.Current());
    const occ::handle<Geom_CylindricalSurface> c  = occ::down_cast<Geom_CylindricalSurface>(basis_of(face));
    if (c.IsNull()) {
      continue;
    }
    const gp_Pnt o = c->Location();
    if (std::abs(c->Radius() - kR) < 1e-7 && c->Axis().Direction().IsParallel(gp::DZ(), 1e-9) &&
        std::hypot(o.X() - cx, o.Y() - cy) < 1e-7) {
      low = std::min(low, box_of(face).z0);
    }
  }
  return low;
}

// The smallest x of the result's faces near the tab's corner y = 9.25 (their
// boxes reaching below y = 9.5) on the plane z = -3 and on the plane
// x + y = 12.
void step_faces(const TopoDS_Shape& shape, double& step_x, double& diag_x) {
  step_x = std::numeric_limits<double>::infinity();
  diag_x = std::numeric_limits<double>::infinity();
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face               face = TopoDS::Face(f.Current());
    const occ::handle<Geom_Plane>   p    = occ::down_cast<Geom_Plane>(basis_of(face));
    const Box                       b    = box_of(face);
    if (p.IsNull() || b.y0 > 9.5) {
      continue;
    }
    const gp_Dir n = p->Axis().Direction();
    if (n.IsParallel(gp::DZ(), 1e-9) && std::abs(p->Location().Z() + 3.0) < 1e-7) {
      step_x = std::min(step_x, b.x0);
    }
    if (n.IsParallel(gp_Dir(1.0, 1.0, 0.0), 1e-9)) {
      diag_x = std::min(diag_x, b.x0);
    }
  }
}

void test_rounding_rolls_on_past_a_narrow_step() {
  const TopoDS_Shape body = tab_on_step();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 15);
  // The end face's five edges: x = 3, above the step.
  const std::vector<TopoDS_Edge> outline =
    port::edges_where(body, [](const gp_Pnt& q) { return std::abs(q.X() - 3.0) < 1e-7 && q.Z() > -2.999; });
  CHECK(outline.size() == 5);
  const TopoDS_Shape rounded = port::rounded(body, outline, kR);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return;
  }
  double step_x = 0.0, diag_x = 0.0;
  step_faces(rounded, step_x, diag_x);
  const double low  = cylinder_low(rounded, 2.0, 10.25);
  const double high = cylinder_low(rounded, 2.0, 11.75);
  std::printf("five edges rounded 1: valid %d, %d faces, volume %.6f (body %.6f), cylinders down to %.4f and %.4f, "
              "step's top from x = %.4f, diagonal from x = %.4f\n",
              port::valid(rounded) ? 1 : 0, port::count_of(rounded, TopAbs_FACE), port::volume_of(rounded),
              port::volume_of(body), low, high, step_x, diag_x);
  // (Without the patch an open shell: the cut on the bottom degenerate.)
  CHECK(port::valid(rounded));
  CHECK(port::count_of(rounded, TopAbs_FACE) == 20);
  CHECK(std::abs(low + 5.0) < 1e-6);
  CHECK(std::abs(high + 3.6) < 1e-6);
  // The circle about (2, 10.25) crosses x + y = 12 at x = (7.5 + sqrt 7.75) / 4.
  const double cross = (7.5 + std::sqrt(7.75)) / 4.0;
  CHECK(std::abs(step_x - cross) < 1e-5);
  CHECK(std::abs(diag_x - cross) < 1e-5);
  // (84.1143 in the OCCT lab, the body 85.4951. The tab's top corners, where
  // the top arcs are tighter than the ball, are the arcs' own ball rolled
  // between the roundings as the stored designs build them (port patch
  // 4997); the walk round the arcs, before it, gave 84.0874.)
  CHECK(std::abs(port::volume_of(rounded) - 84.1143) < 2e-4);
  // (The roundings' approximation tolerance, 1e-4. Port patch 4997 as first
  // merged raised it above this bound: its corners were fitted to 1e-4 and
  // their points given 1e-3; now fitted to a tenth of it, the points their
  // real gaps, mitcad#4997, mitcad#5078.)
  CHECK(port::max_tolerance(rounded) < 2e-4);
}

} // namespace

MITCAD_PORT_TEST("4931", test_rounding_rolls_on_past_a_narrow_step);
