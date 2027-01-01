// SPDX-License-Identifier: MIT
// Port patch 7527 (mitcad#7527): two surfaces that touch and cross in a point
// on the seam of one of them have a section of four pieces that meet in it,
// two on each side of the seam.
//
// Two bent tubes of radius 1 (tori bent to 38 mm), all tolerances 4e-6 mm, the
// second one across the first: bent the other way, they touch exactly on top
// and below, each time on the seam of one of the two. Common was empty in one
// order, and in both with the second tube as a B-spline.
//
// Beside it: the second one at 45 degrees; the first one rolled about its axis,
// so that its seam passes the point within and beyond the section's tolerance
// of 8.1e-6 mm; and the section alone. The two a hair apart are in the test of
// patch 7654, tubes farther apart in those of 7350 and 7448, a straight tube in
// that of 7212.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Section.hxx>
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
// middle): 10 mm of it about the origin, its seam on the outer side.
TopoDS_Shape bent_tube(double middle, const gp_Dir& round, const gp_Dir& along) {
  const gp_Ax2       axes(gp_Pnt(0.0, 0.0, middle), round, along);
  const TopoDS_Shape whole = BRepPrimAPI_MakeTorus(axes, 38.0, 1.0).Shape();
  const double       x     = std::abs(round.Y()) > 0.5 ? 5.0 : 2.0;
  const double       y     = std::abs(round.Y()) > 0.5 ? 2.0 : 4.0;
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-x, -y, -3.0), 2.0 * x, 2.0 * y, 6.0).Shape();
  BRepAlgoAPI_Common common;
  return result_of(common, whole, window);
}

// Along x, bent downwards: its seam is on top.
TopoDS_Shape first_tube() { return bent_tube(-38.0, gp::DY(), gp::DX()); }
// Along y, bent upwards: its seam is below.
TopoDS_Shape second_tube() { return bent_tube(38.0, gp::DX(), gp::DZ()); }

TopoDS_Shape turned(const TopoDS_Shape& shape, const gp_Dir& about, double angle) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp::Origin(), about), angle);
  return BRepBuilderAPI_Transform(shape, turn, true).Shape();
}

// Common, Fuse and Cut in both orders: valid, every edge of two faces, and
// volumes that agree with each other and with `in_common` mm3. No edge or vertex
// of Fuse is wider than `widest` mm.
void check_pair(const char* what, const TopoDS_Shape& tube, const TopoDS_Shape& other_tube, double in_common,
                double widest) {
  if (tube.IsNull() || other_tube.IsNull()) {
    return;
  }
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
    std::printf("%s%s: common %.4f of %.4f, fuse %.4f, cut %.4f, tolerance %.1e\n", what,
                reversed ? ", reversed" : "", held[0], in_common, held[1], held[2],
                port::max_tolerance(shapes[1]));
    CHECK(port::max_tolerance(shapes[1]) <= widest);
    CHECK(std::abs(held[0] - in_common) <= 1.0e-3);
    CHECK(std::abs(held[1] + held[0] - volumes[0] - volumes[1]) <= 2.0e-3);
    CHECK(std::abs(held[2] + held[0] - volumes[reversed ? 1 : 0]) <= 2.0e-3);
  }
}

void test_tubes_touching_on_a_seam() {
  const TopoDS_Shape first  = first_tube();
  const TopoDS_Shape second = second_tube();
  if (first.IsNull() || second.IsNull()) {
    return;
  }
  check_pair("two tori", second, first, 5.3332, 1.0e-5);
  check_pair("a torus and a B-spline", BRepBuilderAPI_NurbsConvert(second, true).Shape(), first, 5.3332, 1.0e-5);
}

// Another geometry: the pieces of the section leave the seam at other angles.
// Without the patch they end short of the point and a vertex 7.5e-5 mm wide
// holds them together.
void test_tubes_at_45_degrees() {
  const TopoDS_Shape second = second_tube();
  if (!second.IsNull()) {
    const TopoDS_Shape across = turned(second, gp::DZ(), 0.25 * std::acos(-1.0));
    check_pair("at 45 degrees", BRepBuilderAPI_NurbsConvert(across, true).Shape(), first_tube(), 7.5354,
               1.0e-5);
  }
}

// The seam `aside` mm from the point. Within the section's tolerance (8.1e-6
// mm, the two faces' and the fuzzy value) the point is on it; at 1e-5 and 1e-3
// mm it is beside it, but the surfaces are not told apart from there to it.
void test_seam_beside_the_point() {
  const TopoDS_Shape first  = first_tube();
  const TopoDS_Shape second = second_tube();
  if (first.IsNull() || second.IsNull()) {
    return;
  }
  const TopoDS_Shape spline = BRepBuilderAPI_NurbsConvert(second, true).Shape();
  for (const double aside : {4.0e-6, 1.0e-5, 1.0e-3}) {
    char name[48];
    std::snprintf(name, sizeof name, "seam %.0e mm aside", aside);
    check_pair(name, spline, turned(first, gp::DX(), aside), 5.3332, 1.0e-4);
  }
}

// The section alone, another caller: every line ends on another one.
void test_section_has_no_free_end() {
  const TopoDS_Shape first  = first_tube();
  const TopoDS_Shape second = second_tube();
  if (first.IsNull() || second.IsNull()) {
    return;
  }
  for (const bool reversed : {false, true}) {
    BRepAlgoAPI_Section section;
    const TopoDS_Shape  lines =
        result_of(section, within(reversed ? second : first), within(reversed ? first : second));
    if (lines.IsNull()) {
      return;
    }
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices, edges;
    TopExp::MapShapes(lines, TopAbs_VERTEX, vertices);
    TopExp::MapShapes(lines, TopAbs_EDGE, edges);
    std::vector<int> ends(static_cast<std::size_t>(vertices.Extent()) + 1, 0);
    for (int i = 1; i <= edges.Extent(); ++i) {
      for (TopExp_Explorer end(edges(i), TopAbs_VERTEX); end.More(); end.Next()) {
        ++ends[static_cast<std::size_t>(vertices.FindIndex(end.Current()))];
      }
    }
    CHECK(edges.Extent() > 0);
    // four pieces meet on top and four below
    CHECK(std::count(ends.begin(), ends.end(), 4) == 2);
    CHECK(std::count(ends.begin() + 1, ends.end(), 1) == 0);
  }
}

} // namespace

MITCAD_PORT_TEST("7527", test_tubes_touching_on_a_seam);
MITCAD_PORT_TEST("7527", test_tubes_at_45_degrees);
MITCAD_PORT_TEST("7527", test_seam_beside_the_point);
MITCAD_PORT_TEST("7527", test_section_has_no_free_end);
