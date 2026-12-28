// SPDX-License-Identifier: MIT
// Port patch 7350 (mitcad#7350): an edge that passes through a face twice,
// close together, and is off it in between by a little more than the
// tolerances is not in that face.
//
// A straight tube of radius 1 across a bent one of the same radius (a torus
// bent to 38 mm), 1e-5 mm higher, all tolerances 4e-6 mm. The bent tube's seam
// goes into the straight one next to the point where the two almost touch and
// comes out 0.009 mm on. More than half of that piece is within the tolerances
// of the straight tube's face, so it was put into it, across that face's own
// seam: Fuse and Cut were not valid.
//
// Beside it: 8.3e-6 mm higher, just more than the tolerances of the two (their
// sum and the fuzzy value, 8.1e-6 mm), and 1.2e-5 mm, where less than half of
// the piece is within them; 1e-5 mm lower, where the straight tube's seam goes
// through the bent one; and a ball that dips into a plate, its seam through the
// plate's flat face: 7e-6 mm deep it touches the plate, and 1e-5 mm deep they
// have a lens in common, which was lost.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

const double kTolerance = 4.0e-6;

TopoDS_Shape result_of(BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& object,
                       const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.SetRunParallel(true);
  operation.Build();
  CHECK(operation.IsDone());
  return operation.IsDone() ? operation.Shape() : TopoDS_Shape();
}

// How many edges do not have two faces, a ball's poles left out.
int badly_used_edges(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  std::vector<int> uses(static_cast<std::size_t>(edges.Extent()) + 1, 0);
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
      if (BRep_Tool::Degenerated(TopoDS::Edge(edge.Current()))) {
        uses[static_cast<std::size_t>(edges.FindIndex(edge.Current()))] = 2;
        continue;
      }
      ++uses[static_cast<std::size_t>(edges.FindIndex(edge.Current()))];
    }
  }
  return static_cast<int>(std::count_if(uses.begin() + 1, uses.end(), [](int n) { return n != 2; }));
}

TopoDS_Shape within(const TopoDS_Shape& shape) {
  ShapeFix_ShapeTolerance().SetTolerance(shape, kTolerance);
  return shape;
}

// The bent tube over x from -5 to 5, its middle at the origin.
TopoDS_Shape bent_tube() {
  const gp_Ax2       axes(gp_Pnt(0.0, 0.0, -38.0), gp::DY(), gp::DX());
  const TopoDS_Shape whole  = BRepPrimAPI_MakeTorus(axes, 38.0, 1.0).Shape();
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -2.0, -3.0), 10.0, 4.0, 6.0).Shape();
  BRepAlgoAPI_Common common;
  const TopoDS_Shape tube = result_of(common, whole, window);
  return tube.IsNull() ? tube : within(tube);
}

// The straight tube, 8 mm long, `angle` from the x axis, its seam on top.
TopoDS_Shape straight_tube(double angle, double higher) {
  const gp_Dir along(std::cos(angle), std::sin(angle), 0.0);
  const gp_Pnt start(-4.0 * along.X(), -4.0 * along.Y(), higher);
  return within(BRepPrimAPI_MakeCylinder(gp_Ax2(start, along, gp::DZ()), 1.0, 8.0).Shape());
}

// Common, Fuse and Cut in both orders: valid, every edge of two faces, one
// solid united, `in_common` solids in common, and volumes that agree with each
// other's.
void check_pair(const char* what, double by, const TopoDS_Shape& one, const TopoDS_Shape& other,
                int in_common) {
  const double volumes[2] = {port::volume_of(one), port::volume_of(other)};
  for (const bool reversed : {false, true}) {
    const TopoDS_Shape& first  = reversed ? other : one;
    const TopoDS_Shape& second = reversed ? one : other;
    BRepAlgoAPI_Common  common;
    BRepAlgoAPI_Fuse    fuse;
    BRepAlgoAPI_Cut     cut;
    const TopoDS_Shape  shapes[3] = {result_of(common, first, second), result_of(fuse, first, second),
                                     result_of(cut, first, second)};
    double              held[3]   = {0.0, 0.0, 0.0};
    for (int i = 0; i < 3; ++i) {
      if (shapes[i].IsNull()) {
        return;
      }
      held[i] = port::volume_of(shapes[i]);
      CHECK(port::valid(shapes[i]));
      CHECK(badly_used_edges(shapes[i]) == 0);
    }
    std::printf("%s, %.1e mm%s: common %.4f, fuse %.4f, cut %.4f, tolerance %.1e\n", what, by,
                reversed ? ", reversed" : "", held[0], held[1], held[2], port::max_tolerance(shapes[1]));
    CHECK(std::abs(held[1] + held[0] - volumes[0] - volumes[1]) <= 2.0e-3);
    CHECK(std::abs(held[2] + held[0] - volumes[reversed ? 1 : 0]) <= 2.0e-3);
    CHECK(port::count_of(shapes[0], TopAbs_SOLID) == in_common);
    CHECK(port::count_of(shapes[1], TopAbs_SOLID) == 1);
  }
}

const double kEighth = 0.25 * std::acos(-1.0);

void test_tubes_a_hair_apart_where_they_almost_touch() {
  const TopoDS_Shape bent = bent_tube();
  if (bent.IsNull()) {
    return;
  }
  check_pair("tubes at a right angle", 1.0e-5, straight_tube(2.0 * kEighth, 1.0e-5), bent, 1);
  check_pair("tubes at 45 degrees", 1.0e-5, straight_tube(kEighth, 1.0e-5), bent, 1);
  check_pair("tubes at 45 degrees", -1.0e-5, straight_tube(kEighth, -1.0e-5), bent, 1);
}

void test_tubes_just_beyond_the_tolerances_and_well_beyond() {
  const TopoDS_Shape bent = bent_tube();
  if (bent.IsNull()) {
    return;
  }
  for (const double higher : {8.3e-6, 1.2e-5}) {
    check_pair("tubes at a right angle", higher, straight_tube(2.0 * kEighth, higher), bent, 1);
  }
}

void test_ball_dipping_into_a_plate() {
  const TopoDS_Shape ball = within(BRepPrimAPI_MakeSphere(1.0).Shape());
  for (const double deep : {7.0e-6, 1.0e-5}) {
    const TopoDS_Shape plate =
        within(BRepPrimAPI_MakeBox(gp_Pnt(1.0 - deep, -2.0, -2.0), 1.0, 4.0, 4.0).Shape());
    check_pair("ball in a plate", deep, ball, plate, deep > 2.0 * kTolerance ? 1 : 0);
  }
}

} // namespace

MITCAD_PORT_TEST("7350", test_tubes_a_hair_apart_where_they_almost_touch);
MITCAD_PORT_TEST("7350", test_tubes_just_beyond_the_tolerances_and_well_beyond);
MITCAD_PORT_TEST("7350", test_ball_dipping_into_a_plate);
