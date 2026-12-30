// SPDX-License-Identifier: MIT
// Port patch 7816: a crescent groove's floor rounded far from the origin is a
// valid body, by the exact check too, with no tolerance grown to cover a fault.
//
// The body is that of port tests 7115 and 7140, a cylinder of radius 8 with a
// groove of radius 5.5 cut from z = 20 up, its axis 12 from the cylinder's,
// moved in the floor's plane; the floor's edge with the wall is rounded. At
// 22000 with 2.5 the body passed the usual check with a tolerance of 4e5 mm, at
// 30000 with 3 and at 100000 it was not valid. The second body has a cylinder of
// 10 and a groove of 7, its axis 15 from the cylinder's: not valid at 100000.
//
// The volumes expected are from an integral made without OCCT, as in port tests
// 6340 and 7140: over the floor up to the wall, to the lowest of the balls that
// roll on the rim and touch the wall.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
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

// A cylinder and the groove cut from it: their radii and the distance of their
// axes, and a box round the part near the floor.
struct Crescent {
  double post;
  double groove;
  double apart;
  gp_Pnt low;
  gp_Pnt high;
};

const Crescent kFirst{8.0, 5.5, 12.0, gp_Pnt(-3.6, 6.0, 19.9), gp_Pnt(3.6, 8.1, 23.5)};
const Crescent kWide{10.0, 7.0, 15.0, gp_Pnt(-5.0, 7.5, 19.9), gp_Pnt(5.0, 10.1, 24.4)};

TopoDS_Shape grooved(const Crescent& sizes) {
  const gp_Dir       up(0.0, 0.0, 1.0);
  const gp_Ax2       axis(gp_Pnt(0.0, 0.0, 1.0), up);
  const gp_Ax2       groove_axis(gp_Pnt(0.0, sizes.apart, 20.0), up);
  const TopoDS_Shape post   = BRepPrimAPI_MakeCylinder(axis, sizes.post, 29.0).Shape();
  const TopoDS_Shape groove = BRepPrimAPI_MakeCylinder(groove_axis, sizes.groove, 15.0).Shape();
  return BRepAlgoAPI_Cut(post, groove).Shape();
}

TopoDS_Shape moved(const TopoDS_Shape& shape, double x, double y) {
  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(x, y, 0.0));
  return BRepBuilderAPI_Transform(shape, shift, true).Shape();
}

// The volume of the part near the floor, by its mesh, the body at the origin.
double volume_near_floor(const Crescent& sizes, const TopoDS_Shape& shape) {
  const TopoDS_Shape             box  = BRepPrimAPI_MakeBox(sizes.low, sizes.high).Shape();
  const TopoDS_Shape             part = BRepBuilderAPI_Copy(BRepAlgoAPI_Common(shape, box).Shape()).Shape();
  const BRepMesh_IncrementalMesh mesher(part, 0.003, false, 0.035);
  CHECK(mesher.IsDone());
  GProp_GProps props;
  BRepGProp::VolumeProperties(part, props, false, false, true);
  return props.Mass();
}

// Rounds the floor's edge with the wall, the body moved by x and y; `added` is
// the volume expected.
void check_rounded_far(const Crescent& sizes, double x, double y, double radius, double added) {
  const TopoDS_Shape             body  = moved(grooved(sizes), x, y);
  const double                   wall  = sizes.apart - sizes.groove;
  const std::vector<TopoDS_Edge> edges = port::edges_where(
      body, [x, y, wall](const gp_Pnt& middle) { return middle.Distance(gp_Pnt(x, y + wall, 20.0)) < 1e-4; });
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  const TopoDS_Shape result = port::rounded(body, edges, radius);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  const bool   usual     = port::valid(result);
  const bool   exact     = BRepCheck_Analyzer(result, true, false, true).IsValid();
  const int    solids    = port::count_of(result, TopAbs_SOLID);
  const int    faces     = port::count_of(result, TopAbs_FACE);
  const double tolerance = port::max_tolerance(result);
  std::printf("at (%.9g, %.9g), rounded with %g: usual check %s, exact check %s, %d solids, %d faces (expected 7), "
              "tolerance %.3g\n",
              x, y, radius, usual ? "valid" : "not valid", exact ? "valid" : "not valid", solids, faces, tolerance);
  CHECK(usual);
  CHECK(exact);
  CHECK(solids == 1);
  CHECK(faces == 7);
  CHECK(tolerance < 1e-3);
  if (!usual || solids != 1 || tolerance >= 1e-3) {
    return;
  }
  // (Measured at the origin: a mesh's volume loses its digits far away.)
  const double volume = volume_near_floor(sizes, moved(result, -x, -y)) - volume_near_floor(sizes, moved(body, -x, -y));
  std::printf("  %.5f added (expected %.5f)\n", volume, added);
  CHECK(std::abs(volume - added) < 0.015);
}

// The intersection's line swung past the point where the ball touches the side.
void test_floor_rounded_at_22000() { check_rounded_far(kFirst, 22000.0, 0.0, 2.5, 4.3877); }

// The sections beside that point were taken from the ball's mirror image: the
// rounding of the coordinates kept them from being found.
void test_floor_rounded_at_30000() { check_rounded_far(kFirst, 30000.0, 0.0, 3.0, 5.2371); }

// Both: no line between the cut's ends.
void test_floor_rounded_at_100000() { check_rounded_far(kFirst, 100000.0, 0.0, 2.8, 4.9034); }

// The line and its own curve on the rounding lie 0.00004 apart at the first
// place and 0.00086 at the second, on both sides of the patch's limit of
// 0.0001; at the third there is no line between the cut's ends, also with the
// cut computed near the origin.
void test_cut_by_the_line_and_by_sections() {
  check_rounded_far(kFirst, -80000.0, -60000.0, 2.35, 4.1200);
  check_rounded_far(kFirst, 60000.0, -80000.0, 3.0, 5.2371);
  check_rounded_far(kFirst, 11560.578, -121.049, 3.044, 5.3095);
}

// A groove of other sizes.
void test_floor_of_a_wider_groove() { check_rounded_far(kWide, 100000.0, 0.0, 3.2, 9.7785); }

} // namespace

MITCAD_PORT_TEST("7816", test_floor_rounded_at_22000);
MITCAD_PORT_TEST("7816", test_floor_rounded_at_30000);
MITCAD_PORT_TEST("7816", test_floor_rounded_at_100000);
MITCAD_PORT_TEST("7816", test_cut_by_the_line_and_by_sections);
MITCAD_PORT_TEST("7816", test_floor_of_a_wider_groove);
