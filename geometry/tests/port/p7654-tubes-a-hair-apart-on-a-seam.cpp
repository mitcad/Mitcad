// SPDX-License-Identifier: MIT
// Port patch 7654 (mitcad#7654): two surfaces that miss touching by 1e-12 to
// 2e-7 mm next to the seam of one of them are taken as touching there: the
// section's lines end in the one point.
//
// Two bent tubes of radius 1 (tori bent to 38 mm), one across the other and
// bent the other way, the second one a hair higher, at a right angle and at 45
// degrees, as a torus and as a B-spline, with exact tolerances and with 4e-6
// mm. Common was empty at some of these gaps and right at others, with no order
// in it.
//
// And a cylinder across a torus, both B-splines, that cross in two points 0.098
// mm apart: each branch of the section is there once. And nearer to each other, at
// both sides of the three zones within which a line may stop short of a crossing.
//
// Tubes that touch exactly are in the tests of the patches 7527 and 7632, those
// 2e-6 mm apart and more in those of 7350 and 7448.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BOPAlgo_PaveFiller.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAPI_IntSS.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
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
#include <gp_Ax3.hxx>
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

// Along x and bent downwards.
TopoDS_Shape first_tube() { return bent_tube(-38.0, gp::DY(), gp::DX(), 5.0, 2.0); }

// Along y and bent upwards, turned about the vertical and `higher` mm up.
TopoDS_Shape second_tube(double degrees, double higher, bool as_spline) {
  gp_Trsf turn, up;
  turn.SetRotation(gp_Ax1(gp::Origin(), gp::DZ()), degrees * std::acos(-1.0) / 180.0);
  up.SetTranslation(gp_Vec(0.0, 0.0, higher));
  const TopoDS_Shape tube =
      BRepBuilderAPI_Transform(bent_tube(38.0, gp::DX(), gp::DZ(), 2.0, 4.0), up * turn, true).Shape();
  return as_spline ? BRepBuilderAPI_NurbsConvert(tube, true).Shape() : tube;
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

// The gaps of the report, and 1.9e-7 mm, just within the patch's limit of
// 2e-7 mm.
void check_gaps(double degrees, double in_common) {
  const TopoDS_Shape first = first_tube();
  for (const bool as_spline : {false, true}) {
    for (const double tolerance : {0.0, 4.0e-6}) {
      for (const double higher : {1.0e-12, 1.0e-11, 1.0e-10, 1.0e-9, 5.0e-9, 2.0e-8, 5.0e-8, 1.0e-7, 1.9e-7}) {
        const TopoDS_Shape one   = second_tube(degrees, higher, as_spline);
        const TopoDS_Shape other = BRepBuilderAPI_Transform(first, gp_Trsf(), true).Shape();
        if (tolerance > 0.0) {
          ShapeFix_ShapeTolerance().SetTolerance(one, tolerance);
          ShapeFix_ShapeTolerance().SetTolerance(other, tolerance);
        }
        char name[80];
        std::snprintf(name, sizeof name, "%s at %.0f degrees, %.1e mm apart, tolerance %.0e",
                      as_spline ? "B-spline" : "torus", degrees, higher, tolerance);
        check_pair(name, one, other, in_common);
      }
    }
  }
}

void test_tubes_a_hair_apart_at_a_right_angle() { check_gaps(0.0, 5.3332); }

// Another geometry: the lines leave the seam at other angles.
void test_tubes_a_hair_apart_at_45_degrees() { check_gaps(45.0, 7.5354); }

// Another caller: the B-spline tube split by the other one is three solids.
void test_tube_split_by_one_a_hair_apart() {
  const TopoDS_Shape             tube = second_tube(45.0, 1.0e-7, true);
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(tube);
  tools.Append(first_tube());
  BRepAlgoAPI_Splitter splitter;
  splitter.SetArguments(objects);
  splitter.SetTools(tools);
  splitter.Build();
  CHECK(splitter.IsDone());
  if (!splitter.IsDone()) {
    return;
  }
  CHECK(port::valid(splitter.Shape()));
  CHECK(port::count_of(splitter.Shape(), TopAbs_SOLID) == 3);
  CHECK(std::abs(port::volume_of(splitter.Shape()) - port::volume_of(tube)) <= 2.0e-3);
}

// The section of a cylinder of radius r along y and a torus of radii 6 and 1, both on
// the plane z = 0 and both B-splines, that cross in two points there: the four branches,
// the two along the tube and what is between the points, each of them once.
void check_rod_across_ring(double r, double tolerance) {
  const double                    down = -0.5 * std::acos(-1.0);
  const occ::handle<Geom_Surface> rod  = new Geom_RectangularTrimmedSurface(
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(-r, 0.0, r), gp::DY(), gp_Dir(0.0, 0.0, -1.0)), r), -0.9, 0.9, 3.0,
      7.0);
  const occ::handle<Geom_Surface> ring = new Geom_RectangularTrimmedSurface(
      new Geom_ToroidalSurface(gp_Ax3(gp_Pnt(5.0, 5.0, 1.0), gp::DZ(), gp_Dir(-1.0, 0.0, 0.0)), 6.0, 1.0), -0.4, 0.4,
      down - 0.9, down + 0.9);
  const GeomAPI_IntSS section(GeomConvert::SurfaceToBSplineSurface(rod), GeomConvert::SurfaceToBSplineSurface(ring),
                              tolerance);
  CHECK(section.IsDone());
  if (!section.IsDone()) {
    return;
  }
  double length = 0.0;
  for (int i = 1; i <= section.NbLines(); ++i) {
    length += GCPnts_AbscissaPoint::Length(GeomAdaptor_Curve(section.Line(i)));
  }
  std::printf("radius %.5f, tolerance %.2e: %d lines, %.4f mm in all\n", r, tolerance, section.NbLines(), length);
  CHECK(length > 7.4);
  CHECK(length < 7.7);
}

// The points are 0.098 and 0.085 mm apart. The walked lines stop 0.005 mm short of them;
// walked again up to the points, the branches were there twice: 11.10 and 9.47 mm in all.
void test_a_branch_that_stopped_short_is_there_once() {
  for (const double r : {0.9998, 0.99985}) {
    check_rod_across_ring(r, 1.0e-7);
  }
}

// The same bodies where the next crossing is just outside the three zones within
// which a line is taken for one that stopped short, and just inside: with a radius
// of 0.9999 the points are 0.07 mm apart, and three zones are as much at a
// tolerance between 1.55e-6 and 1.6e-6 mm. Inside, the piece between the points ends in the
// next one and was taken away: 6.72 mm in all, before port patch 8116.
void test_the_next_crossing_at_the_reach_of_a_line_that_stopped_short() {
  for (const double tolerance : {1.5e-6, 1.55e-6, 1.6e-6, 1.65e-6}) {
    check_rod_across_ring(0.9999, tolerance);
  }
}

} // namespace

MITCAD_PORT_TEST("7654", test_tubes_a_hair_apart_at_a_right_angle);
MITCAD_PORT_TEST("7654", test_tubes_a_hair_apart_at_45_degrees);
MITCAD_PORT_TEST("7654", test_tube_split_by_one_a_hair_apart);
MITCAD_PORT_TEST("7654", test_a_branch_that_stopped_short_is_there_once);
MITCAD_PORT_TEST("7654", test_the_next_crossing_at_the_reach_of_a_line_that_stopped_short);
