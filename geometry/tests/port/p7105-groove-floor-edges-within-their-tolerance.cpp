// SPDX-License-Identifier: MIT
// Port patch 7105 (mitcad#7105): the curves of a groove floor's rounding lie
// within their edges' tolerances all along them.
//
// The body of port test 6340: a cylinder of radius 8 (z 1..30) with a crescent
// groove cut from z = 20 up, its wall 5.5 at the floor, its axis 12 from the
// first one's. The floor's edge with the wall is rounded, the ball resting on
// the floor's rim and rolling on past the groove's lips, where the cylinder's
// side cuts the rounding.
//
// That cut ends in the point where the ball touches the side, where the
// sections of the rounding crowd. At some radii and slopes of the wall the
// cut's curve on the rounding lay off it there by up to thirteen times its
// edge's tolerance, between the 23 even places the usual check looks at: the
// usual check found the body valid, the exact one did not. With 9 and with 3
// the curve was projected badly; with 1.8 it was projected well and spoiled
// when the edge was given its same parameters.
//
// The volumes expected are from an integral made without OCCT, as in port test
// 6340: over the floor and the wall, to the lowest of the balls that roll on
// the rim and touch the wall.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Curve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

// The grooved cylinder: the wall's radius is 5.5 at the floor and `above` at
// 15 over it.
TopoDS_Shape grooved(double above) {
  const gp_Dir       up(0.0, 0.0, 1.0);
  const TopoDS_Shape post = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 1.0), up), 8.0, 29.0).Shape();
  const gp_Ax2       axis(gp_Pnt(0.0, 12.0, 20.0), up);
  const TopoDS_Shape groove = above == 5.5 ? BRepPrimAPI_MakeCylinder(axis, 5.5, 15.0).Shape()
                                           : BRepPrimAPI_MakeCone(axis, 5.5, above, 15.0).Shape();
  return BRepAlgoAPI_Cut(post, groove).Shape();
}

// Valid by the check that looks for the largest distance of each edge from
// its faces all along it.
bool valid_all_along(const TopoDS_Shape& shape) {
  return !shape.IsNull() && BRepCheck_Analyzer(shape, true, false, true).IsValid();
}

// How far the edge farthest off one of its faces is from it, over its own
// tolerance: at even places, and at places ever closer to both ends.
double farthest_over_tolerance(const TopoDS_Shape& shape) {
  std::vector<double> places;
  for (int i = 0; i <= 200; ++i) {
    places.push_back(i / 200.0);
  }
  for (int i = 0; i <= 200; ++i) {
    const double gap = std::pow(10.0, -2.0 - 0.03 * i);
    places.push_back(gap);
    places.push_back(1.0 - gap);
  }
  double worst = 0.0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face&        face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face, false);
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      double                          first = 0.0, last = 0.0, first2d = 0.0, last2d = 0.0;
      const occ::handle<Geom_Curve>   curve   = BRep_Tool::Curve(edge, first, last);
      const occ::handle<Geom2d_Curve> on_face = BRep_Tool::CurveOnSurface(edge, face, first2d, last2d);
      CHECK(!curve.IsNull() && !on_face.IsNull());
      if (curve.IsNull() || on_face.IsNull()) {
        continue;
      }
      for (const double place : places) {
        const double   t  = first + (last - first) * place;
        const gp_Pnt2d uv = on_face->Value(t);
        worst             = std::max(worst, surface.Value(uv.X(), uv.Y()).Distance(curve->Value(t))
                                              / BRep_Tool::Tolerance(edge));
      }
    }
  }
  return worst;
}

// The volume of the part near the floor; by its mesh where asked.
double volume_near_floor(const TopoDS_Shape& shape, bool by_mesh) {
  const TopoDS_Shape box  = BRepPrimAPI_MakeBox(gp_Pnt(-3.6, 6.0, 19.9), gp_Pnt(3.6, 8.1, 22.5)).Shape();
  const TopoDS_Shape part = BRepAlgoAPI_Common(shape, box).Shape();
  if (!by_mesh) {
    return port::volume_of(part);
  }
  const TopoDS_Shape             meshed = BRepBuilderAPI_Copy(part).Shape();
  const BRepMesh_IncrementalMesh mesher(meshed, 0.003, false, 0.035);
  CHECK(mesher.IsDone());
  GProp_GProps props;
  BRepGProp::VolumeProperties(meshed, props, false, false, true);
  return props.Mass();
}

// Rounds the floor's edge with the wall; `added` is the volume expected and
// `loosest` the largest tolerance allowed. The volume is integrated, or taken
// from a mesh: OCCT's integral along the edges' curves reads the crowded faces
// of the rounding with 3 up to 0.04 too large, the mesh all within 0.01.
void check_rounded(const char* what, double above, double radius, double added, double loosest,
                   bool by_mesh = false) {
  const TopoDS_Shape             body  = grooved(above);
  const std::vector<TopoDS_Edge> edges = port::edges_where(
      body, [](const gp_Pnt& middle) { return middle.Distance(gp_Pnt(0.0, 6.5, 20.0)) < 1e-4; });
  CHECK(edges.size() == 1U);
  if (edges.size() != 1U) {
    return;
  }
  const TopoDS_Shape result = port::rounded(body, edges, radius);
  CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
  if (result.IsNull()) {
    return;
  }
  const bool   exact     = valid_all_along(result);
  const double off       = farthest_over_tolerance(result);
  const double tolerance = port::max_tolerance(result);
  const double volume    = volume_near_floor(result, by_mesh) - volume_near_floor(body, by_mesh);
  std::printf("%s: %s all along its edges, a curve at most %.3g times its tolerance off its face, tolerance %.3g, "
              "%.5f added (expected %.5f)\n",
              what, exact ? "valid" : "not valid", off, tolerance, volume, added);
  CHECK(exact);
  CHECK(off <= 1.01);
  CHECK(tolerance < loosest);
  CHECK(std::abs(volume - added) < (by_mesh ? 0.015 : 1.5e-3));
}

void test_wall_square_to_the_floor_rounded_with_1_8() {
  check_rounded("a wall of 5.5 throughout, 1.8", 5.5, 1.8, 3.0563, 1e-3);
}

void test_wall_widening_to_9() { check_rounded("a wall of 5.5 widening to 9, 2", 9.0, 2.0, 2.4488, 1e-3); }

} // namespace

MITCAD_PORT_TEST("7105", test_wall_square_to_the_floor_rounded_with_1_8);
MITCAD_PORT_TEST("7105", test_wall_widening_to_9);
