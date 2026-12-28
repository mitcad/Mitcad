// SPDX-License-Identifier: MIT
// Port patch 7070 (mitcad#7070): the curves of a rounding's edges stay on
// their faces all along them where the rounding rolls on past its end.
//
// The body of port test 6340 whose wall is square to the floor: a cylinder of
// radius 8 (z 1..30) with a crescent groove cut from z = 20 up by a cylinder
// of 5.5, its axis 12 from the first one's. The floor's edge with the wall is
// rounded with 2, the ball resting on the floor's rim and rolling on past the
// groove's lips, where the cylinder's side cuts the rounding.
//
// That cut ends in a corner of the rounding's surface, where the ball touches
// the cylinder's side. The walk's sections crowd there, and the surface's last
// spans are so short that its polynomials leave it at once past its end
// (5.8e4 mm off at 5e-6 past it). The cut's curve on the surface was fitted
// well, but strayed 3.6e-5 past that end just before the corner: up to 3.7e7
// mm off the face and back within the last 1e-5 of its range. The usual check
// looks at 23 even places along an edge and found the body valid; the exact
// one did not.
//
// The second body (mitcad#7332) is a block with such a groove in its flat side,
// the floor at most 1 wide: without the patch one such curve, its poles up to
// 2.8e-4 past the end, ran over 1e5 mm off.
//
// The volumes expected are from an integral made without OCCT, the first one
// port test 6340's.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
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

// Valid by the check that looks for the largest distance of each edge from
// its faces all along it.
bool valid_all_along(const TopoDS_Shape& shape) {
  return !shape.IsNull() && BRepCheck_Analyzer(shape, true, false, true).IsValid();
}

// How far the edge farthest off one of its faces is from it, over its own
// tolerance: at even places, and at places ever closer to both ends.
double farthest_over_tolerance(const TopoDS_Shape& shape) {
  std::vector<double> places;
  for (int i = 0; i <= 100; ++i) {
    places.push_back(i / 100.0);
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

// The volume of the part near the floor.
double volume_near_floor(const TopoDS_Shape& shape) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, 4.0, 19.0), gp_Pnt(5.0, 9.0, 24.0)).Shape();
  return port::volume_of(BRepAlgoAPI_Common(shape, box).Shape());
}

// Cuts a groove of 5.5 from z = 20 up into the body, its wall's middle at y =
// `wall`, and rounds the floor's edge with the wall with 2; `added` is the
// volume expected.
void check_rounded(const TopoDS_Shape& whole, double wall, double added) {
  const gp_Ax2                   axis(gp_Pnt(0.0, wall + 5.5, 20.0), gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Shape             groove = BRepPrimAPI_MakeCylinder(axis, 5.5, 15.0).Shape();
  const TopoDS_Shape             body   = BRepAlgoAPI_Cut(whole, groove).Shape();
  const std::vector<TopoDS_Edge> edges  = port::edges_where(
      body, [wall](const gp_Pnt& middle) { return middle.Distance(gp_Pnt(0.0, wall, 20.0)) < 1e-4; });
  CHECK(edges.size() == 1U);
  if (edges.size() != 1U) {
    return;
  }
  const TopoDS_Shape result = port::rounded(body, edges, 2.0);
  CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
  if (result.IsNull()) {
    return;
  }
  const bool   exact  = valid_all_along(result);
  const double off    = farthest_over_tolerance(result);
  const double volume = volume_near_floor(result) - volume_near_floor(body);
  std::printf("%s all along its edges, a curve at most %.3g times its tolerance off its face, tolerance %.3g, "
              "%.5f added (expected %.4f)\n",
              exact ? "valid" : "not valid", off, port::max_tolerance(result), volume, added);
  CHECK(exact);
  CHECK(off <= 1.01);
  // (No tolerance grown to cover a curve: port test 6340's limit.)
  CHECK(port::max_tolerance(result) < 2.5e-3);
  CHECK(std::abs(volume - added) < 1.5e-3);
}

void test_floor_of_a_groove_square_to_its_wall() {
  const gp_Ax2 axis(gp_Pnt(0.0, 0.0, 1.0), gp_Dir(0.0, 0.0, 1.0));
  check_rounded(BRepPrimAPI_MakeCylinder(axis, 8.0, 29.0).Shape(), 6.5, 3.4624);
}

// The groove cut into a block's flat side: the rim the ball rolls on is
// straight, and a plane cuts the rounding past the lips.
void test_floor_of_a_groove_in_a_flat_side() {
  check_rounded(BRepPrimAPI_MakeBox(gp_Pnt(-10.0, -10.0, 1.0), gp_Pnt(10.0, 8.0, 30.0)).Shape(), 7.0, 2.2384);
}

} // namespace

MITCAD_PORT_TEST("7070", test_floor_of_a_groove_square_to_its_wall);
MITCAD_PORT_TEST("7070", test_floor_of_a_groove_in_a_flat_side);
