// SPDX-License-Identifier: MIT
// Port patch 6396: a section that ends inside an edge two bodies share splits
// it, and the vertex there keeps the tolerance of the edge's pieces
// (mitcad#6396, a follow-up of mitcad#6337).
//
// The cut of a wall by the same wall up to 0.006 mm off it failed: the vertex
// was shrunk to the section's tolerance (0.0001 mm) although it also ends the
// pieces of an edge that is one edge of both walls only within 0.0156 mm. On
// the other wall's edge the vertex was then out of reach and got the
// parameter of the edge's far end: a piece of no length.
//
// Here two cubic faces of 60 x 30 (plain numbers, no design's) lie within a
// few thousandths of each other. The second is moved sideways, so that the
// long edges are one edge only within the tolerances of both (0.004 each,
// the faces' 0.0001), and crosses the first along a line that ends at that
// edge. At six places common, cut and fuse all failed without the patch (the
// OCCT lab's case 6396-sheets-crossing-on-an-edge-they-share, which runs more).
//
// test_sheets_crossing_on_a_shared_edge: common, cut and fuse of the two
// faces are done and valid: the common is the whole face, 1860.95 mm2, and
// the cut leaves nothing. Two places moved the other way and one with another
// slant were right before too.
// test_plates_crossing_on_a_shared_edge: three of the six as plates 10 thick,
// which failed too: the common is the whole plate, 18000 mm3.

#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

constexpr double kEdgeTolerance = 0.004;
constexpr double kFaceTolerance = 1.0e-4;
// Of one face, and of one plate 10 thick: the integral of the height drops
// out, the outline is 60 x 30.
constexpr double kArea = 1860.95;
constexpr double kVolume = 60.0 * 30.0 * 10.0;

// A place of the second face: moved by `aside` in y, and higher than the first
// by rise (x - 23 - slant y) / 60.
struct Place {
  double slant;
  double aside;
  double rise;
};

// The places at which the booleans failed without the patch.
constexpr Place kFailed[] = {{0.0, -0.0055, 0.002}, {0.0, -0.0055, 0.004}, {0.0, -0.0075, 0.004},
                             {0.0, -0.0095, 0.004}, {5.0, -0.0055, 0.002}, {5.0, -0.0075, 0.002}};

// A cubic face over 0..60 x aside..aside + 30, x and y linear in its
// parameters 0..7 (10 x 10 poles at the averages of three knots).
TopoDS_Face sheet(const Place& place) {
  constexpr int kPoles = 10;
  constexpr double kFlat[] = {0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 7.0, 7.0, 7.0};
  const auto along = [&](int pole) { return (kFlat[pole + 1] + kFlat[pole + 2] + kFlat[pole + 3]) / 21.0; };
  NCollection_Array2<gp_Pnt> poles(1, kPoles, 1, kPoles);
  for (int i = 0; i < kPoles; ++i) {
    for (int j = 0; j < kPoles; ++j) {
      const double x = 60.0 * along(i);
      const double y = 30.0 * along(j);
      poles(i + 1, j + 1) = gp_Pnt(x, y + place.aside,
                                   2.0 * std::sin(2.0 * kPi * x / 60.0) + 0.2 * y * y / 30.0 +
                                       place.rise * (x - 23.0 - place.slant * y) / 60.0);
    }
  }
  NCollection_Array1<double> knots(1, kPoles - 2);
  NCollection_Array1<int> mults(1, kPoles - 2);
  for (int k = 1; k <= kPoles - 2; ++k) {
    knots(k) = k - 1.0;
    mults(k) = k == 1 || k == kPoles - 2 ? 4 : 1;
  }
  const occ::handle<Geom_BSplineSurface> surface = new Geom_BSplineSurface(poles, knots, knots, mults, mults, 3, 3);
  return BRepBuilderAPI_MakeFace(surface, Precision::Confusion()).Face();
}

// The face, or the plate 10 thick below it, with the tolerances above.
TopoDS_Shape body(const Place& place, bool plate) {
  const TopoDS_Face face = sheet(place);
  const TopoDS_Shape shape =
      plate ? BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, -10.0)).Shape() : TopoDS_Shape(face);
  ShapeFix_ShapeTolerance tolerance;
  tolerance.SetTolerance(shape, kFaceTolerance, TopAbs_FACE);
  tolerance.SetTolerance(shape, kEdgeTolerance, TopAbs_VERTEX);
  tolerance.SetTolerance(shape, kEdgeTolerance, TopAbs_EDGE);
  return shape;
}

double size_of(const TopoDS_Shape& shape, bool plate) {
  GProp_GProps props;
  if (plate) {
    BRepGProp::VolumeProperties(shape, props, 1.0e-6);
  } else {
    BRepGProp::SurfaceProperties(shape, props, 1.0e-6);
  }
  return props.Mass();
}

// The boolean, non-destructive as MitCad runs it, is done and valid and is
// `expected` large.
void check(BRepAlgoAPI_BooleanOperation& operation, const char* name, const Place& place, bool plate,
           double expected) {
  NCollection_List<TopoDS_Shape> objects;
  objects.Append(body({0.0, 0.0, 0.0}, plate));
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(body(place, plate));
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.SetRunParallel(false);
  operation.Build();
  const bool done = operation.IsDone() && !operation.HasErrors();
  const bool valid = done && port::valid(operation.Shape());
  const double size = done ? size_of(operation.Shape(), plate) : -1.0;
  std::printf("%s slant %g aside %g rise %g %s: done %d valid %d size %.4f\n", plate ? "plates" : "sheets",
              place.slant, place.aside, place.rise, name, done ? 1 : 0, valid ? 1 : 0, size);
  CHECK(done);
  CHECK(valid);
  // (The two faces differ by less than 0.01 mm2, the plates by 0.1 mm3.)
  CHECK(std::abs(size - expected) < (plate ? 1.0 : 0.05));
  CHECK(port::valid(objects.First()));
  CHECK(port::valid(tools.First()));
}

void check_place(const Place& place, bool plate) {
  const double whole = plate ? kVolume : kArea;
  BRepAlgoAPI_Common common;
  check(common, "common", place, plate, whole);
  BRepAlgoAPI_Cut cut;
  check(cut, "cut", place, plate, 0.0);
  BRepAlgoAPI_Fuse fuse;
  check(fuse, "fuse", place, plate, whole);
}

void test_sheets_crossing_on_a_shared_edge() {
  for (const Place& place : kFailed) {
    check_place(place, false);
  }
  // Right before too.
  check_place({0.0, 0.0055, 0.002}, false);
  check_place({0.0, 0.0075, 0.004}, false);
  check_place({2.0, -0.0055, 0.004}, false);
}

void test_plates_crossing_on_a_shared_edge() {
  for (const Place& place : {kFailed[0], kFailed[2], kFailed[5]}) {
    check_place(place, true);
  }
}

} // namespace

MITCAD_PORT_TEST("6396", test_sheets_crossing_on_a_shared_edge);
MITCAD_PORT_TEST("6396", test_plates_crossing_on_a_shared_edge);
