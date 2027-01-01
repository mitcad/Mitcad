// SPDX-License-Identifier: MIT
// Port patch 7632 (mitcad#7632): two surfaces that touch and cross in a point
// a hair beside the seam of one of them. The section's piece from the point
// to the seam is there, though the line that goes on behind the seam ends
// close to it, and a line that goes straight through the point is split there.
//
// Two bent tubes of radius 1 (tori bent to 38 mm), all tolerances 4e-6 mm, one
// across the other and bent the other way: they touch exactly on top and
// below. The first one is rolled about its axis, so that its seam passes the
// point on top 0.002 to 0.02 mm beside it. At 0.01 mm Common was empty in both
// orders, with the second tube as a torus and as a B-spline.
//
// The seam on the point or up to 0.001 mm beside it is in the test of patch
// 7527.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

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

// How many edges do not have two faces.
int badly_used_edges(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  std::vector<int> uses(static_cast<std::size_t>(edges.Extent()) + 1, 0);
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
      ++uses[static_cast<std::size_t>(edges.FindIndex(edge.Current()))];
    }
  }
  return static_cast<int>(std::count_if(uses.begin() + 1, uses.end(), [](int n) { return n != 2; }));
}

TopoDS_Shape within(const TopoDS_Shape& shape) {
  ShapeFix_ShapeTolerance().SetTolerance(shape, kTolerance);
  return shape;
}

// A tube of radius 1 bent to 38 mm round the axis `round` through (0, 0,
// middle), cut out by a box of 2x by 2y about the origin; its seam is on the
// outer side.
TopoDS_Shape bent_tube(double middle, const gp_Dir& round, const gp_Dir& along, double x, double y) {
  const TopoDS_Shape whole =
      BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0.0, 0.0, middle), round, along), 38.0, 1.0).Shape();
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-x, -y, -3.0), 2.0 * x, 2.0 * y, 6.0).Shape();
  BRepAlgoAPI_Common common;
  return result_of(common, whole, window);
}

// Along x and bent downwards, its seam `aside` mm from the top.
TopoDS_Shape first_tube(double aside) {
  const TopoDS_Shape tube = bent_tube(-38.0, gp::DY(), gp::DX(), 5.0, 2.0);
  if (tube.IsNull()) {
    return tube;
  }
  gp_Trsf roll;
  roll.SetRotation(gp_Ax1(gp::Origin(), gp::DX()), aside);
  return BRepBuilderAPI_Transform(tube, roll, true).Shape();
}

// Along y and bent upwards.
TopoDS_Shape second_tube() { return bent_tube(38.0, gp::DX(), gp::DZ(), 2.0, 4.0); }

// Common, Fuse and Cut in both orders: valid, every edge of two faces, and
// volumes that agree with each other and with the 5.3332 mm3 in common.
void check_pair(const char* what, double aside, const TopoDS_Shape& tube, const TopoDS_Shape& other_tube) {
  const TopoDS_Shape one        = within(tube);
  const TopoDS_Shape other      = within(other_tube);
  const double       volumes[2] = {port::volume_of(one), port::volume_of(other)};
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
    std::printf("%s, seam %.3f mm aside%s: common %.4f, fuse %.4f, cut %.4f, tolerance %.1e\n", what, aside,
                reversed ? ", reversed" : "", held[0], held[1], held[2], port::max_tolerance(shapes[1]));
    CHECK(std::abs(held[0] - 5.3332) <= 1.0e-3);
    CHECK(std::abs(held[1] + held[0] - volumes[0] - volumes[1]) <= 2.0e-3);
    CHECK(std::abs(held[2] + held[0] - volumes[reversed ? 1 : 0]) <= 2.0e-3);
  }
}

void test_seam_beside_the_point_where_tubes_touch() {
  const TopoDS_Shape second = second_tube();
  if (second.IsNull()) {
    return;
  }
  const TopoDS_Shape spline = BRepBuilderAPI_NurbsConvert(second, true).Shape();
  for (const double aside : {0.002, 0.005, 0.01, 0.02}) {
    const TopoDS_Shape first = first_tube(aside);
    if (first.IsNull()) {
      return;
    }
    check_pair("two tori", aside, second, first);
    check_pair("a torus and a B-spline", aside, spline, first);
  }
}

} // namespace

MITCAD_PORT_TEST("7632", test_seam_beside_the_point_where_tubes_touch);
