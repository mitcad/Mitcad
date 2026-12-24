// SPDX-License-Identifier: MIT
// Port patch 6107 (mitcad#6107): the distance between two arcs that are at
// one distance all along without being on one axis.
//
// A block with rounded upright edges (10 mm) and its front's rim rounded
// 2 mm, shelled 2 mm inside: the rim's rounding closes up to its centre
// line, so the inside corner's edge (an arc of radius 8) starts at the
// centre of the rounding's end arc (radius 2), square to its plane. Every
// point of the end arc is 2 mm from the inside corner's edge. OCCT's
// curve/curve extrema then took the two for arcs on one axis and raised
// StdFail_NotDone without a message, and with it the distance of the two
// shapes (BRepExtrema_DistShapeShape), which the shell's notes ask for.
// The test builds those arcs, and the rounding's face, with OCCT alone and
// asks for their distances both ways round. Arcs that are on one axis
// (above each other, beside each other, half a turn apart) keep theirs.

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kQuarter = test::kPi / 2.0;

// The arc of the circle about `centre`, its axis `axis` and angles from
// `from`, between the angles.
TopoDS_Edge arc(const gp_Pnt& centre, const gp_Dir& axis, const gp_Dir& from, double radius, double first,
                double last) {
  return BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(centre, axis, from), radius), first, last).Edge();
}

// The inside corner's edge: radius 8 about (10, 10, 28), from (2, 10, 28)
// to (10, 2, 28).
TopoDS_Edge inside_corner() {
  return arc(gp_Pnt(10.0, 10.0, 28.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(-1.0, 0.0, 0.0), 8.0, 0.0, kQuarter);
}

// The end arc of the rounding along the front's straight edge: radius 2
// about (10, 2, 28) in the plane x = 10, from the front to the side.
TopoDS_Edge rounding_end() {
  return arc(gp_Pnt(10.0, 2.0, 28.0), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, -1.0, 0.0), 2.0, -kQuarter, 0.0);
}

// The distance, -1 where the extrema raises or does not finish.
double distance(const TopoDS_Shape& a, const TopoDS_Shape& b, const char* what) {
  try {
    OCC_CATCH_SIGNALS
    BRepExtrema_DistShapeShape measured(a, b);
    if (measured.IsDone() && measured.NbSolution() > 0) {
      return measured.Value();
    }
    std::fprintf(stderr, "%s: no distance\n", what);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: raised '%s'\n", what, failure.what());
  }
  return -1.0;
}

void check_both_ways(const TopoDS_Shape& a, const TopoDS_Shape& b, double expected, const char* what) {
  CHECK_NEAR(distance(a, b, what), expected);
  CHECK_NEAR(distance(b, a, what), expected);
}

void test_arc_to_an_arc_from_its_centre() {
  check_both_ways(rounding_end(), inside_corner(), 2.0, "the rounding's end arc and the inside corner's edge");
}

void test_rounding_to_the_edge_it_closes_up_to() {
  // The rounding's face itself: a quarter of a cylinder of radius 2 about
  // the line through (10, 2, 28) along X, 30 long.
  const gp_Cylinder cylinder(gp_Ax3(gp_Pnt(10.0, 2.0, 28.0), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, -1.0, 0.0)), 2.0);
  const TopoDS_Face rounding = BRepBuilderAPI_MakeFace(cylinder, -kQuarter, 0.0, 0.0, 30.0).Face();
  CHECK(BRepAdaptor_Surface(rounding).GetType() == GeomAbs_Cylinder);
  check_both_ways(rounding, inside_corner(), 2.0, "the rounding and the inside corner's edge");
}

void test_arcs_on_one_axis_keep_their_distance() {
  const TopoDS_Edge corner = inside_corner();
  const gp_Pnt centre(10.0, 10.0, 28.0);
  const gp_Dir up(0.0, 0.0, 1.0);
  const gp_Dir from(-1.0, 0.0, 0.0);
  check_both_ways(corner, arc(centre, up, from, 10.0, 0.0, kQuarter), 2.0, "the same angles, a larger radius");
  check_both_ways(corner, arc(gp_Pnt(10.0, 10.0, 30.0), up, from, 8.0, 0.0, kQuarter), 2.0,
                  "the same arc 2 mm higher");
  // Half a turn apart: from (20, 10, 28) to (10, 20, 28).
  check_both_ways(corner, arc(centre, up, gp_Dir(1.0, 0.0, 0.0), 10.0, 0.0, kQuarter), std::sqrt(164.0),
                  "half a turn apart");
  // Beside the corner's end, 0.2 radians further round.
  check_both_ways(corner, arc(centre, up, gp_Dir(0.0, -1.0, 0.0), 10.0, 0.2, kQuarter),
                  std::sqrt(164.0 - 160.0 * std::cos(0.2)), "beside each other");
}

} // namespace

MITCAD_PORT_TEST("6107", test_arc_to_an_arc_from_its_centre);
MITCAD_PORT_TEST("6107", test_rounding_to_the_edge_it_closes_up_to);
MITCAD_PORT_TEST("6107", test_arcs_on_one_axis_keep_their_distance);
