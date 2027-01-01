// SPDX-License-Identifier: MIT
// Port patch 7843 (mitcad#7843): where two surfaces miss touching by 2e-7 to
// 4e-6 mm, each line of their section goes on along its own branch past the
// place, also where no seam goes through the branches.
//
// Two bent tubes of radius 1 (tori bent to 38 mm), one across the other and
// bent the other way, the second one a hair higher. At 80 degrees their seams
// lie between the two branches of the section, 3e-3 mm and less from each, and
// the walk ended between the two, inside both faces: Common was empty, or
// everything. And a straight tube, a cylinder and a B-spline, across the bent
// one.
//
// Where a seam goes through the branches is in the test of the patch 7733.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <vector>

#include <BOPAlgo_PaveFiller.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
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
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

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

// A tube of radius 1 bent to 38 mm round the axis `round` through (0, 0,
// middle), cut out by a box of 2x by 2y about the origin; its seam is on the
// outer side.
TopoDS_Shape bent_tube(double middle, const gp_Dir& round, const gp_Dir& along, double x, double y) {
  const TopoDS_Shape whole =
      BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0.0, 0.0, middle), round, along), 38.0, 1.0).Shape();
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-x, -y, -3.0), 2.0 * x, 2.0 * y, 6.0).Shape();
  return BRepAlgoAPI_Common(whole, window).Shape();
}

TopoDS_Shape as_wanted(const TopoDS_Shape& tube, bool as_spline, double tolerance) {
  const TopoDS_Shape shape = as_spline ? BRepBuilderAPI_NurbsConvert(tube, true).Shape()
                                       : BRepBuilderAPI_Transform(tube, gp_Trsf(), true).Shape();
  if (tolerance > 0.0) {
    ShapeFix_ShapeTolerance().SetTolerance(shape, tolerance);
  }
  return shape;
}

// Common, Fuse and Cut in both orders, of one intersection each: valid, every
// edge of two faces, and volumes that agree with each other and with the
// `in_common` mm3.
void check_pair(const char* what, const TopoDS_Shape& one, const TopoDS_Shape& other, double in_common) {
  const double volumes[2] = {port::volume_of(one), port::volume_of(other)};
  for (const bool reversed : {false, true}) {
    const TopoDS_Shape&            first  = reversed ? other : one;
    const TopoDS_Shape&            second = reversed ? one : other;
    NCollection_List<TopoDS_Shape> both;
    both.Append(first);
    both.Append(second);
    BOPAlgo_PaveFiller filler;
    filler.SetArguments(both);
    filler.SetNonDestructive(true);
    filler.SetRunParallel(true);
    filler.Perform();
    const TopoDS_Shape shapes[3] = {BRepAlgoAPI_Common(first, second, filler).Shape(),
                                    BRepAlgoAPI_Fuse(first, second, filler).Shape(),
                                    BRepAlgoAPI_Cut(first, second, filler).Shape()};
    double             held[3]   = {0.0, 0.0, 0.0};
    bool               is_sound  = true;
    for (int i = 0; i < 3; ++i) {
      is_sound = is_sound && port::valid(shapes[i]) && badly_used_edges(shapes[i]) == 0;
      held[i]  = shapes[i].IsNull() ? 0.0 : port::volume_of(shapes[i]);
    }
    std::printf("%s%s: common %.4f of %.4f, fuse %.4f, cut %.4f, %s\n", what, reversed ? ", reversed" : "", held[0],
                in_common, held[1], held[2], is_sound ? "valid" : "NOT VALID");
    CHECK(is_sound);
    CHECK(std::abs(held[0] - in_common) <= 1.0e-3);
    CHECK(std::abs(held[1] + held[0] - volumes[0] - volumes[1]) <= 2.0e-3);
    CHECK(std::abs(held[2] + held[0] - volumes[reversed ? 1 : 0]) <= 2.0e-3);
  }
}

// Rolled about the axis `along`, which its seam then lies 0.3 mm beside.
TopoDS_Shape rolled(const TopoDS_Shape& tube, const gp_Dir& along) {
  gp_Trsf roll;
  roll.SetRotation(gp_Ax1(gp::Origin(), along), 0.3);
  return BRepBuilderAPI_Transform(tube, roll, true).Shape();
}

// Turned about the vertical and `higher` mm up.
TopoDS_Shape placed(const TopoDS_Shape& tube, double degrees, double higher) {
  gp_Trsf turn, up;
  turn.SetRotation(gp_Ax1(gp::Origin(), gp::DZ()), degrees * std::acos(-1.0) / 180.0);
  up.SetTranslation(gp_Vec(0.0, 0.0, higher));
  return BRepBuilderAPI_Transform(tube, up * turn, true).Shape();
}

// The two as they are and as B-splines, with exact tolerances and with 4e-6 mm,
// `upper` turned and lifted by each of the gaps.
void check_gaps(const char* what, const TopoDS_Shape& upper, const TopoDS_Shape& lower, double degrees,
                double in_common, std::initializer_list<double> gaps) {
  for (const double higher : gaps) {
    const TopoDS_Shape lifted = placed(upper, degrees, higher);
    for (const double tolerance : {0.0, 4.0e-6}) {
      for (const int splines : {0, 1, 2, 3}) {
        char name[128];
        std::snprintf(name, sizeof name, "%s at %.0f degrees, %.1e mm apart, tolerance %.0e, B-splines %d", what,
                      degrees, higher, tolerance, splines);
        check_pair(name, as_wanted(lifted, (splines & 1) != 0, tolerance),
                   as_wanted(lower, (splines & 2) != 0, tolerance), in_common);
      }
    }
  }
}

// Along x and bent downwards; along y and bent upwards.
TopoDS_Shape first_tube() { return bent_tube(-38.0, gp::DY(), gp::DX(), 5.0, 2.0); }
TopoDS_Shape second_tube() { return bent_tube(38.0, gp::DX(), gp::DZ(), 2.0, 4.0); }

// Along x, its seam on the side.
TopoDS_Shape straight_tube() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-5.0, 0.0, 0.0), gp::DX(), gp::DY()), 1.0, 10.0).Shape();
}

// Below and above 3e-7 mm, up to which the tubes are taken as touching, and the
// widest gap of the report.
void test_bent_tubes_a_hair_apart() {
  check_gaps("two bent tubes", second_tube(), first_tube(), 80.0, 19.3106, {2.5e-7, 3.1e-7, 1.0e-6, 4.0e-6});
}

void test_straight_tube_nearly_along_a_bent_one() {
  check_gaps("a straight tube and a bent one", straight_tube(), second_tube(), 45.0, 7.5411, {1.0e-6});
  check_gaps("a straight tube and a bent one", straight_tube(), second_tube(), 70.0, 14.7439, {2.5e-7, 4.0e-7, 2.0e-6});
}

// Another geometry: no seam near the place, so that all of it is inside both
// faces. A walk made a loop there: it left its branch for a step and came back.
void test_bent_tubes_rolled_off_their_seams() {
  check_gaps("two rolled tubes", rolled(second_tube(), gp::DY()), rolled(first_tube(), gp::DX()), 80.0, 19.3486,
             {3.1e-7, 1.0e-6});
}

// The section alone, another caller: its lines go round the tubes and end
// nowhere, so in each of its vertices two edges end.
void test_section_ends_nowhere() {
  for (const bool reversed : {false, true}) {
    const TopoDS_Shape  one = first_tube(), other = placed(second_tube(), 80.0, 4.0e-7);
    BRepAlgoAPI_Section section(reversed ? other : one, reversed ? one : other, false);
    section.Build();
    CHECK(section.IsDone());
    if (!section.IsDone()) {
      return;
    }
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices, edges;
    TopExp::MapShapes(section.Shape(), TopAbs_VERTEX, vertices);
    TopExp::MapShapes(section.Shape(), TopAbs_EDGE, edges);
    std::vector<int> ends(static_cast<std::size_t>(vertices.Extent()) + 1, 0);
    for (int i = 1; i <= edges.Extent(); ++i) {
      for (TopExp_Explorer end(edges(i), TopAbs_VERTEX); end.More(); end.Next()) {
        ++ends[static_cast<std::size_t>(vertices.FindIndex(end.Current()))];
      }
    }
    CHECK(edges.Extent() > 0);
    CHECK(std::count(ends.begin() + 1, ends.end(), 2) == vertices.Extent());
  }
}

} // namespace

MITCAD_PORT_TEST("7843", test_bent_tubes_a_hair_apart);
MITCAD_PORT_TEST("7843", test_straight_tube_nearly_along_a_bent_one);
MITCAD_PORT_TEST("7843", test_bent_tubes_rolled_off_their_seams);
MITCAD_PORT_TEST("7843", test_section_ends_nowhere);
