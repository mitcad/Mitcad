// SPDX-License-Identifier: MIT
// Port patch 7140: a crescent groove's floor rounded with 2.5, and with radii
// around it, has no edge whose curve runs off its face.
//
// The body is that of port test 6340 with the wall square to the floor: a
// cylinder of radius 8 with a groove of radius 5.5 cut from z = 20 up, its axis
// 12 from the cylinder's. The floor's edge with the wall is rounded, the ball
// resting on the floor's rim and rolling on past the groove's lips, where the
// cylinder's side cuts the rounding.
//
// With 2.5 the curve of one of those cuts on the rounding ran up to 1.2e-4 past
// the end of the rounding's surface, whose polynomials leave it at once there:
// 2.3e5 mm off the face. The usual check, which looks at 23 even places along
// an edge, found the body valid; the exact one did not.
//
// The volumes expected are from an integral made without OCCT, as in port test
// 6340: over the floor up to the wall, to the lowest of the balls that roll on
// the rim and touch the wall.
//
// Knots are inserted into a cut's curve until moving its poles onto the surface
// leaves it as near to the cut as its places are: 1.1 times their distance and
// Precision::Confusion() more. The last tests round with radii whose curves
// come out just within that and just past it (mitcad#7762).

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

// The body, `scale` times its size.
TopoDS_Shape grooved(double scale) {
  const gp_Dir       up(0.0, 0.0, 1.0);
  const TopoDS_Shape post =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, scale), up), 8.0 * scale, 29.0 * scale).Shape();
  const TopoDS_Shape groove =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 12.0 * scale, 20.0 * scale), up), 5.5 * scale, 15.0 * scale).Shape();
  return BRepAlgoAPI_Cut(post, groove).Shape();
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

// The volume of the part near the floor, by its mesh: OCCT's integral along
// the edges' curves reads the crowded faces of these roundings up to 0.07 too
// large.
double volume_near_floor(const TopoDS_Shape& shape, double scale) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-3.6 * scale, 6.0 * scale, 19.9 * scale),
                                               gp_Pnt(3.6 * scale, 8.1 * scale, 23.5 * scale))
                               .Shape();
  const TopoDS_Shape             part = BRepBuilderAPI_Copy(BRepAlgoAPI_Common(shape, box).Shape()).Shape();
  const BRepMesh_IncrementalMesh mesher(part, 0.003 * scale, false, 0.035);
  CHECK(mesher.IsDone());
  GProp_GProps props;
  BRepGProp::VolumeProperties(part, props, false, false, true);
  return props.Mass();
}

// Rounds the floor's edge with the wall; `added` is the volume expected. Both
// are those of the body in its own size, which is built `scale` times as large.
void check_rounded(double radius, double added, double scale = 1.0) {
  const TopoDS_Shape             body  = grooved(scale);
  const std::vector<TopoDS_Edge> edges = port::edges_where(
      body, [scale](const gp_Pnt& middle) {
        return middle.Distance(gp_Pnt(0.0, 6.5 * scale, 20.0 * scale)) < 1e-4;
      });
  CHECK(edges.size() == 1U);
  if (edges.size() != 1U) {
    return;
  }
  const TopoDS_Shape result = port::rounded(body, edges, radius * scale);
  const bool         ok     = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  CHECK(ok);
  if (!ok) {
    std::printf("rounded with %g: not one valid solid\n", radius);
    return;
  }
  const bool   exact     = BRepCheck_Analyzer(result, true, false, true).IsValid();
  const double off       = farthest_over_tolerance(result);
  const double tolerance = port::max_tolerance(result);
  const double volume =
      (volume_near_floor(result, scale) - volume_near_floor(body, scale)) / (scale * scale * scale);
  std::printf("rounded with %g: %s all along its edges, a curve at most %.3g times its tolerance off its face, "
              "tolerance %.3g, %.5f added (expected %.5f)\n",
              radius, exact ? "valid" : "not valid", off, tolerance, volume, added);
  CHECK(exact);
  CHECK(off <= 1.01);
  // (A tolerance grown to cover such a curve would pass the check too.)
  CHECK(tolerance < 1e-3);
  CHECK(std::abs(volume - added) < 0.015);
}

void test_floor_rounded_with_2_5() { check_rounded(2.5, 4.3877); }

void test_floor_rounded_with_radii_below() {
  check_rounded(2.4, 4.2102);
  check_rounded(2.45, 4.2993);
}

void test_floor_rounded_with_radii_above() {
  check_rounded(2.55, 4.4753);
  check_rounded(2.6, 4.5622);
}

// In the OCCT lab: with 1.96 the moved poles of one cut's curve leave it
// 2.0023e-5 off the cut, 0.4 % within the limit, and it is taken so; with 2.2
// 1.6177e-5, 2.6 % past it, and one more round of knots brings it to 1.415e-5.
void test_moved_poles_just_within_and_past_what_is_near() {
  check_rounded(1.96, 3.3833);
  check_rounded(2.2, 3.8450);
}

// The same where the distances are of the size of Precision::Confusion(): on a
// body 50 times smaller one cut's curve comes 1.189e-7 off, 5 % within the
// limit, and the other's 1.912e-7, 10 % past it.
void test_small_groove_floor_rounded() { check_rounded(2.1, 3.6562, 0.02); }

} // namespace

MITCAD_PORT_TEST("7140", test_floor_rounded_with_2_5);
MITCAD_PORT_TEST("7140", test_floor_rounded_with_radii_below);
MITCAD_PORT_TEST("7140", test_floor_rounded_with_radii_above);
MITCAD_PORT_TEST("7140", test_moved_poles_just_within_and_past_what_is_near);
MITCAD_PORT_TEST("7140", test_small_groove_floor_rounded);
