// SPDX-License-Identifier: MIT
// Port patch 7115: a crescent groove's floor rounded with 2.8 is a valid body
// with the right volume, as with the radii around it.
//
// The body is that of port test 6340 with the wall square to the floor: a
// cylinder of radius 8 with a groove of radius 5.5 cut from z = 20 up, its axis
// 12 from the cylinder's. The floor's edge with the wall is rounded, the ball
// resting on the floor's rim and rolling on past the groove's lips, where the
// cylinder's side cuts the rounding.
//
// Where the ball touches that side the section's equations have a double root,
// the ball and its mirror image below the floor. Near it the sections that the
// approximation asks for came out short of the root or on the mirror image:
// with 2.8 the piece past one lip was refused and the body was not valid
// (tolerance 2.6, 22.8 mm3 added), with 2.7 and 3 the pieces met the rounding
// within 0.015 and 0.02 only.
//
// The volumes expected are from an integral made without OCCT, as in port test
// 6340: over the floor up to the wall, to the lowest of the balls that roll on
// the rim and touch the wall.
//
// Newton's method, which finds those sections again, stops at a thousandth of
// the solver's tolerance, or where the rounding of the coordinates holds its
// steps up, if that is within the tolerance. How large that rounding is depends
// on the distance from the origin, so the body is rounded there and far away, on
// both sides of either limit (mitcad#7762).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

TopoDS_Shape grooved() {
  const gp_Dir       up(0.0, 0.0, 1.0);
  const TopoDS_Shape post   = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 1.0), up), 8.0, 29.0).Shape();
  const TopoDS_Shape groove = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 12.0, 20.0), up), 5.5, 15.0).Shape();
  return BRepAlgoAPI_Cut(post, groove).Shape();
}

TopoDS_Shape moved_along_x(const TopoDS_Shape& shape, double distance) {
  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(distance, 0.0, 0.0));
  return BRepBuilderAPI_Transform(shape, shift, true).Shape();
}

// The volume of the part near the floor, by its mesh: OCCT's integral along
// the edges' curves reads the crowded faces of these roundings up to 0.07 too
// large.
double volume_near_floor(const TopoDS_Shape& shape) {
  const TopoDS_Shape             box  = BRepPrimAPI_MakeBox(gp_Pnt(-3.6, 6.0, 19.9), gp_Pnt(3.6, 8.1, 23.5)).Shape();
  const TopoDS_Shape             part = BRepBuilderAPI_Copy(BRepAlgoAPI_Common(shape, box).Shape()).Shape();
  const BRepMesh_IncrementalMesh mesher(part, 0.003, false, 0.035);
  CHECK(mesher.IsDone());
  GProp_GProps props;
  BRepGProp::VolumeProperties(part, props, false, false, true);
  return props.Mass();
}

// Rounds the floor's edge with the wall, the body `away` from the origin along
// X; `added` is the volume expected.
void check_rounded(double radius, double added, double away = 0.0) {
  const TopoDS_Shape             body  = away == 0.0 ? grooved() : moved_along_x(grooved(), away);
  const std::vector<TopoDS_Edge> edges = port::edges_where(
      body, [away](const gp_Pnt& middle) { return middle.Distance(gp_Pnt(away, 6.5, 20.0)) < 1e-4; });
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  const TopoDS_Shape result = port::rounded(body, edges, radius);
  const bool         ok     = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  CHECK(ok);
  if (!ok) {
    std::printf("rounded with %g, %g from the origin: not one valid solid\n", radius, away);
    return;
  }
  // The rounding and a piece past each lip, with the four faces of the body
  // left.
  const int    faces     = port::count_of(result, TopAbs_FACE);
  const double tolerance = port::max_tolerance(result);
  // (Measured at the origin: a mesh's volume loses its digits far away.)
  const double volume =
      volume_near_floor(moved_along_x(result, -away)) - volume_near_floor(moved_along_x(body, -away));
  std::printf("rounded with %g, %g from the origin: one valid solid, %d faces (expected 7), tolerance %.3g, "
              "%.5f added (expected %.5f)\n",
              radius, away, faces, tolerance, volume, added);
  CHECK(faces == 7);
  CHECK(tolerance < 1e-3);
  CHECK(std::abs(volume - added) < 0.015);
}

void test_floor_rounded_with_2_8() { check_rounded(2.8, 4.9034); }

void test_floor_rounded_with_radii_below() {
  check_rounded(2.6, 4.5616);
  check_rounded(2.7, 4.7337);
}

void test_floor_rounded_with_radii_above() {
  check_rounded(2.9, 5.0712);
  check_rounded(3.0, 5.2371);
}

// At the origin (the tests above) every section ends at a thousandth of the
// solver's tolerance. In the OCCT lab: at 1000 the steps of 46 sections of 643
// stop shrinking above that and within the tolerance; at 10000 those of 17 of
// 30, all still within it; at 18000 those of one do not come within it, and
// that section stays as the solver found it.
void test_floor_rounded_far_from_the_origin() {
  check_rounded(2.8, 4.9034, 1000.0);
  check_rounded(2.6, 4.5616, 10000.0);
  check_rounded(2.6, 4.5616, 18000.0);
}

} // namespace

MITCAD_PORT_TEST("7115", test_floor_rounded_with_2_8);
MITCAD_PORT_TEST("7115", test_floor_rounded_with_radii_below);
MITCAD_PORT_TEST("7115", test_floor_rounded_with_radii_above);
MITCAD_PORT_TEST("7115", test_floor_rounded_far_from_the_origin);
