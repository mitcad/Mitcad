// SPDX-License-Identifier: MIT
// Port patch 7898: the flat cap of a groove along an arc, its edge rounded far
// from the origin, is the body it is at the origin.
//
// A block 60 x 80 x 10 with a round tube cut from its top along an arc; the edge
// of the tube's flat end, 1.5 deep in the block, is rounded. The rounding rolls
// on the end's top edge up to the point where the ball touches the block's top.
// The section's equations have a double root there. Moved by 40000 along X and
// rounded with 3 the body was not valid, with a tolerance of 1; at 100000 with 5
// there was none.
//
// The volume added is compared with the one at the origin, the body moved back:
// a mesh's volume loses its digits far away.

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
#include <BRepPrimAPI_MakeTorus.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The radii of the arc and of the tube cut along it.
struct Groove {
  double arc;
  double tube;
};

const Groove kFirst{40.0, 10.0};
const Groove kWide{50.0, 12.0};

constexpr double kTop    = 10.0; // the block's
constexpr double kBottom = 8.5;  // the groove's
constexpr double kStart  = -0.1; // the angles about the arc's axis at which the tube
constexpr double kEnd    = 0.6;  // starts, outside the block, and ends

// The lowest point of the tube's flat end, the middle of the edge rounded.
gp_Pnt foot_of_end(const Groove& sizes) {
  return gp_Pnt(sizes.arc * (1.0 - std::cos(kEnd)), -sizes.arc * std::sin(kEnd), kBottom);
}

TopoDS_Shape grooved(const Groove& sizes) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -40.0, 0.0), 60.0, 40.0, kTop).Shape();
  const gp_Ax2       axis(gp_Pnt(sizes.arc, 0.0, kBottom + sizes.tube), gp_Dir(0.0, 0.0, 1.0),
                          gp_Dir(-std::cos(kStart), -std::sin(kStart), 0.0));
  const TopoDS_Shape tube = BRepPrimAPI_MakeTorus(axis, sizes.arc, sizes.tube, kEnd - kStart).Shape();
  return BRepAlgoAPI_Cut(block, tube).Shape();
}

TopoDS_Shape moved(const TopoDS_Shape& shape, double x) {
  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(x, 0.0, 0.0));
  return BRepBuilderAPI_Transform(shape, shift, true).Shape();
}

// The volume of the part near the tube's end, by its mesh, the body at the origin.
double volume_near_end(const Groove& sizes, const TopoDS_Shape& shape) {
  const gp_Pnt                   foot = foot_of_end(sizes);
  const gp_Pnt                   low(foot.X() - 10.0, foot.Y() - 10.0, 7.0);
  const gp_Pnt                   high(foot.X() + 12.0, foot.Y() + 12.0, 10.1);
  const TopoDS_Shape             box  = BRepPrimAPI_MakeBox(low, high).Shape();
  const TopoDS_Shape             part = BRepBuilderAPI_Copy(BRepAlgoAPI_Common(shape, box).Shape()).Shape();
  const BRepMesh_IncrementalMesh mesher(part, 0.003, false, 0.035);
  CHECK(mesher.IsDone());
  GProp_GProps props;
  BRepGProp::VolumeProperties(part, props, false, false, true);
  return props.Mass();
}

// Rounds the edge of the tube's end, the body moved by x; the volume added, 0
// when the body is not sound.
double added_at(const Groove& sizes, double x, double radius) {
  const TopoDS_Shape             body = moved(grooved(sizes), x);
  const gp_Pnt                   foot = foot_of_end(sizes).Translated(gp_Vec(x, 0.0, 0.0));
  const std::vector<TopoDS_Edge> edges =
      port::edges_where(body, [&foot](const gp_Pnt& middle) { return middle.Distance(foot) < 1e-4; });
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return 0.0;
  }
  const TopoDS_Shape result = port::rounded(body, edges, radius);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return 0.0;
  }
  const bool   usual     = port::valid(result);
  const bool   exact     = BRepCheck_Analyzer(result, true, false, true).IsValid();
  const int    solids    = port::count_of(result, TopAbs_SOLID);
  const double tolerance = port::max_tolerance(result);
  std::printf("at %.9g, rounded with %g: usual check %s, exact check %s, %d solids, %d faces, tolerance %.3g\n", x,
              radius, usual ? "valid" : "not valid", exact ? "valid" : "not valid", solids,
              port::count_of(result, TopAbs_FACE), tolerance);
  CHECK(usual);
  CHECK(exact);
  CHECK(solids == 1);
  CHECK(tolerance < 1e-3);
  if (!usual || solids != 1 || tolerance >= 1e-3) {
    return 0.0;
  }
  return volume_near_end(sizes, moved(result, -x)) - volume_near_end(sizes, moved(body, -x));
}

void check_rounded_far(const Groove& sizes, double x, double radius) {
  const double expected = added_at(sizes, 0.0, radius);
  const double added    = added_at(sizes, x, radius);
  std::printf("  %.5f added (at the origin %.5f)\n", added, expected);
  CHECK(expected > 1.0);
  CHECK(std::abs(added - expected) < 0.01);
}

// The surface strayed by 3 mm in the last 1e-9 of the guide's parameter.
void test_cap_rounded_at_40000() { check_rounded_far(kFirst, 40000.0, 3.0); }

// No body.
void test_cap_rounded_at_100000() { check_rounded_far(kFirst, 100000.0, 5.0); }

// A groove of other sizes.
void test_cap_of_a_wider_groove() { check_rounded_far(kWide, 80000.0, 4.0); }

} // namespace

MITCAD_PORT_TEST("7898", test_cap_rounded_at_40000);
MITCAD_PORT_TEST("7898", test_cap_rounded_at_100000);
MITCAD_PORT_TEST("7898", test_cap_of_a_wider_groove);
