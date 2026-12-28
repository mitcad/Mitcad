// SPDX-License-Identifier: MIT
// Port patch 7152 (mitcad#7152): the thick solid inwards of a body with a
// pole across which it is not smooth. Past port patch 5056's limit the
// pole's offset is no point but is cut where it crosses the axis
// (BRepOffset_Offset::Init). The seam of a face cut so lost its range when
// its second curve on the face was set, and ran from -2e100 to 2e100: the
// arc join built a curve on it and raised "GeomAdaptor_Surface::EvalD0:
// evaluation failed", the sharp join Standard_ConstructionError. A cone's
// seam was as long. The cut also lay beside the axis, where the tangent at
// the pole meets it, by the offset's bend up to there; the pole's vertex got
// a tolerance of 0.005 for it at 0.3 rad.
//
// The body is that of p5056-thick-solid-arc-join-smooth-apex.cpp: a solid of
// revolution whose top is the revolution of a Bezier profile leaving the
// axis eps radians from square to it, down to a cylinder of radius 20 and
// the bottom on z = 0; the thick solid 2 inside (Skin, tolerance 1e-6), the
// bottom removed. Arc joins at eps 0.02, 0.05, 0.1 and 0.3, and at 0.05 with
// the profile run the other way, the pole at the last end of the top's
// parameters; sharp joins at 0.05. Each: done, valid, one solid of 5 faces,
// the volume that of the profile and its offset turned about the axis, the
// wall's inside on the axis where the offset crosses it, no tolerance over
// 1e-4. (0.011, just past the limit, is in geometry.port.5056.) And a cone
// of radius 10 and height 10, 0.5 inside with arc joins, its base removed:
// the cone less the same cone smaller by the wall.

#include <cmath>
#include <cstdio>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// The solid of revolution about +Z (see the head of the file); `pole_last`:
// the profile from the rim to the axis.
TopoDS_Shape pole_body(double eps, bool pole_last) {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(pole_last ? 4 : 1) = gp_Pnt(0.0, 0.0, 10.0);
  poles(pole_last ? 3 : 2) = gp_Pnt(6.0, 0.0, 10.0 - 6.0 * std::tan(eps));
  poles(pole_last ? 2 : 3) = gp_Pnt(14.0, 0.0, 9.0);
  poles(pole_last ? 1 : 4) = gp_Pnt(20.0, 0.0, 7.0);
  const gp_Pnt top(0.0, 0.0, 10.0), foot(0.0, 0.0, 0.0), corner(20.0, 0.0, 0.0), rim(20.0, 0.0, 7.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(new Geom_BezierCurve(poles)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(rim, corner).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(corner, foot).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(foot, top).Edge());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakeRevol(face, gp_Ax1(foot, gp::DZ()), 2.0 * test::kPi).Shape();
}

TopAbs_State state_on_axis(const TopoDS_Shape& solid, double z) {
  BRepClass3d_SolidClassifier classifier(solid, gp_Pnt(0.0, 0.0, z), 1e-7);
  return classifier.State();
}

// The thick solid `wall` inside `body`, its face on z = 0 removed: one valid
// solid of `faces` faces with the volume, its inside on the axis at `apex`.
void check_wall(const char* what, const TopoDS_Shape& body, double wall, GeomAbs_JoinType join, int faces, double volume,
                double apex) {
  CHECK(port::valid(body));
  NCollection_List<TopoDS_Shape> removed;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(f.Current(), box, false, false);
    double x0, y0, z0, x1, y1, z1;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z1 < 1e-6) {
      removed.Append(f.Current());
    }
  }
  CHECK(removed.Extent() == 1);
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, removed, -wall, 1e-6, BRepOffset_Skin, false, false, join);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the thick solid raised '%s'\n", what, failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::printf("%s: not done\n", what);
    return;
  }
  const TopoDS_Shape& result = maker.Shape();
  const double v = port::volume_of(result);
  const double tolerance = port::max_tolerance(result);
  std::printf("%s: %d faces, volume %.4f, largest tolerance %.2g\n", what, port::count_of(result, TopAbs_FACE), v,
              tolerance);
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == faces);
  CHECK(std::abs(v - volume) < 0.02);
  CHECK(tolerance < 1e-4);
  CHECK(state_on_axis(result, apex + 0.01) == TopAbs_IN);
  CHECK(state_on_axis(result, apex - 0.01) == TopAbs_OUT);
  CHECK(state_on_axis(result, 5.0) == TopAbs_OUT);
}

// `apex`: the height at which the offset of the top crosses the axis.
void check_pole(const char* what, double eps, bool pole_last, GeomAbs_JoinType join, double volume, double apex) {
  check_wall(what, pole_body(eps, pole_last), 2.0, join, 5, volume, apex);
}

void test_pole_at_0_02() {
  check_pole("the pole at 0.02 rad", 0.02, false, GeomAbs_Arc, 3815.6989, 7.99959);
}

void test_pole_at_0_05() {
  check_pole("the pole at 0.05 rad", 0.05, false, GeomAbs_Arc, 3813.0381, 7.99747);
}

void test_pole_at_0_1() {
  check_pole("the pole at 0.1 rad", 0.1, false, GeomAbs_Arc, 3808.8272, 7.99010);
}

void test_pole_at_0_3() {
  check_pole("the pole at 0.3 rad", 0.3, false, GeomAbs_Arc, 3794.5721, 7.91588);
}

void test_pole_at_the_last_end() {
  check_pole("the pole at 0.05 rad, last", 0.05, true, GeomAbs_Arc, 3813.0381, 7.99747);
}

void test_pole_with_sharp_joins() {
  check_pole("the pole at 0.05 rad, sharp", 0.05, false, GeomAbs_Intersection, 3813.0381, 7.99747);
}

// The inside of the wall is the cone smaller by 0.5 square to its side.
void test_cone() {
  const double inner = 10.0 - 0.5 * std::sqrt(2.0);
  check_wall("the cone", BRepPrimAPI_MakeCone(10.0, 0.0, 10.0).Shape(), 0.5, GeomAbs_Arc, 3,
             test::kPi * (1000.0 - inner * inner * inner) / 3.0, inner);
}

} // namespace

MITCAD_PORT_TEST("7152", test_pole_at_0_02);
MITCAD_PORT_TEST("7152", test_pole_at_0_05);
MITCAD_PORT_TEST("7152", test_pole_at_0_1);
MITCAD_PORT_TEST("7152", test_pole_at_0_3);
MITCAD_PORT_TEST("7152", test_pole_at_the_last_end);
MITCAD_PORT_TEST("7152", test_pole_with_sharp_joins);
MITCAD_PORT_TEST("7152", test_cone);
