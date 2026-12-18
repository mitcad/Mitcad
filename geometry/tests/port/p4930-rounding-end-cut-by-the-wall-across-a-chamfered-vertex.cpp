// SPDX-License-Identifier: MIT
// Port patch 4930: a rounding ending at a vertex of four edges, where the
// face across the edge one contact ends on (a wall) and the rounding's
// other face (a side) meet at the vertex only, a chamfer between them
// there, is cut by the wall's surface alone: the wall grows down over the
// cut and meets the side from the vertex to the other contact's end, as at
// a vertex of three edges whose face at the end runs on past it
// (mitcad#4930). The end went to PerformIntersectionAtEnd, which found no
// crossing with the chamfer's edge at the vertex and closed the end with
// PerformMoreThreeCorner's filled B-spline patch, reversed and poking past
// the side (the `.f3d` designs store the wall's cut, with no corner face).
//
// A foot (x from 0 to 30, y from -1 to 40, z from -2 to 0) under a block
// (y from 0 to 40, z from 0 to 2) whose edge at x = 30 is chamfered 2 x 2
// down to the foot's top; the foot's front edge is a 45-degree slope from
// (y -1, z -1) up to the block's wall y = 0. The vertex (30, 0, 0) has four
// edges: the slope's side edge, the slope's edge with the wall, the wall's
// edge with the chamfer and the chamfer's edge with the side x = 30. The
// slope's side edge rounded with r = 0.5: the rounding's cylinder (axis
// along (0, 1, 1), its contacts square to each other) is cut by the planes
// y = -1 and y = 0. At y = 0 the cut is a quarter of the ellipse about
// (29.5, 0, -r sqrt 2) with half-axes r and r sqrt 2, from (29.5, 0, 0) on
// the slope's edge with the wall to (30, 0, -r sqrt 2) on the side: the
// wall grows by r * r sqrt 2 (1 - pi / 4) down to that point, the side
// meets it there from the vertex, and the volume taken away is that area
// times the 1 between the two cuts. No face is a B-spline.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_Plane.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kR = 0.5; // the rounding's radius

TopoDS_Shape unified(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, true);
  unify.Build();
  return unify.Shape();
}

// The foot with its sloped front edge, fused with the block chamfered at x = 30.
TopoDS_Shape chamfered_block_on_foot() {
  BRepBuilderAPI_MakePolygon foot_section;
  foot_section.Add(gp_Pnt(0.0, -1.0, -2.0));
  foot_section.Add(gp_Pnt(0.0, 40.0, -2.0));
  foot_section.Add(gp_Pnt(0.0, 40.0, 0.0));
  foot_section.Add(gp_Pnt(0.0, 0.0, 0.0));
  foot_section.Add(gp_Pnt(0.0, -1.0, -1.0));
  foot_section.Close();
  BRepBuilderAPI_MakePolygon block_section;
  block_section.Add(gp_Pnt(0.0, 0.0, 0.0));
  block_section.Add(gp_Pnt(30.0, 0.0, 0.0));
  block_section.Add(gp_Pnt(28.0, 0.0, 2.0));
  block_section.Add(gp_Pnt(0.0, 0.0, 2.0));
  block_section.Close();
  const TopoDS_Shape foot =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(foot_section.Wire()).Face(), gp_Vec(30.0, 0.0, 0.0)).Shape();
  const TopoDS_Shape block =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(block_section.Wire()).Face(), gp_Vec(0.0, 40.0, 0.0)).Shape();
  return unified(BRepAlgoAPI_Fuse(foot, block).Shape());
}

// The edge whose middle point lies within 1e-6 of p.
TopoDS_Edge edge_at(const TopoDS_Shape& body, const gp_Pnt& p) {
  const std::vector<TopoDS_Edge> edges =
    port::edges_where(body, [&p](const gp_Pnt& q) { return q.Distance(p) < 1e-6; });
  CHECK(edges.size() == 1);
  return edges.empty() ? TopoDS_Edge() : edges.front();
}

occ::handle<Geom_Surface> basis_of(const TopoDS_Face& face) {
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
        occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  return surface;
}

// The result's spline faces, and the area of the wall (the plane y = 0).
void wall_and_splines(const TopoDS_Shape& shape, int& splines, int& walls, double& wall_area) {
  splines   = 0;
  walls     = 0;
  wall_area = 0.0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face               face    = TopoDS::Face(f.Current());
    const occ::handle<Geom_Surface> surface = basis_of(face);
    if (surface->DynamicType() == STANDARD_TYPE(Geom_BSplineSurface) ||
        surface->DynamicType() == STANDARD_TYPE(Geom_BezierSurface)) {
      ++splines;
    }
    const occ::handle<Geom_Plane> plane = occ::down_cast<Geom_Plane>(surface);
    if (!plane.IsNull() && std::abs(std::abs(plane->Axis().Direction().Y()) - 1.0) < 1e-9 &&
        std::abs(plane->Location().Y()) < 1e-9) {
      ++walls;
      wall_area += port::area_of(face);
    }
  }
}

// Whether the shape has a vertex within 1e-4 of p.
bool has_vertex_at(const TopoDS_Shape& shape, const gp_Pnt& p) {
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(p) < 1e-4) {
      return true;
    }
  }
  return false;
}

void test_end_cut_by_the_wall_across_the_vertex() {
  const TopoDS_Shape body = chamfered_block_on_foot();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 9);
  const double body_volume = port::volume_of(body);
  CHECK(std::abs(body_volume - 4765.0) < 1e-6);
  int    splines = 0, walls = 0;
  double wall_before = 0.0;
  wall_and_splines(body, splines, walls, wall_before);
  CHECK(walls == 1);
  CHECK(std::abs(wall_before - 58.0) < 1e-9);

  const TopoDS_Edge  side_edge = edge_at(body, gp_Pnt(30.0, -0.5, -0.5));
  const TopoDS_Shape result    = port::rounded(body, {side_edge}, kR);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  double wall_after = 0.0;
  wall_and_splines(result, splines, walls, wall_after);
  const double pi     = std::acos(-1.0);
  const double grown  = kR * kR * std::sqrt(2.0) * (1.0 - pi / 4.0);
  const double volume = port::volume_of(result);
  std::printf("slope's side edge rounded 0.5: valid %d, %d faces, %d splines, wall %.5f mm2 (grown %.5f, "
              "expected %.5f), volume taken %.5f\n",
              port::valid(result) ? 1 : 0, port::count_of(result, TopAbs_FACE), splines, wall_after,
              wall_after - wall_before, grown, body_volume - volume);
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == 10);
  CHECK(splines == 0);
  CHECK(walls == 1);
  // (The filled patch closed the end, and the wall did not grow.)
  CHECK(std::abs(wall_after - wall_before - grown) < 1e-4);
  CHECK(std::abs(body_volume - volume - grown) < 1e-4);
  // The wall meets the side from the vertex down to the contact's end.
  CHECK(has_vertex_at(result, gp_Pnt(30.0, 0.0, -kR * std::sqrt(2.0))));
  CHECK(has_vertex_at(result, gp_Pnt(30.0, 0.0, 0.0)));
  CHECK(has_vertex_at(result, gp_Pnt(30.0 - kR, 0.0, 0.0)));
  // (The new points take the approximation's tolerance, 1e-4.)
  CHECK(port::max_tolerance(result) < 2e-4);
}

} // namespace

MITCAD_PORT_TEST("4930", test_end_cut_by_the_wall_across_the_vertex);
