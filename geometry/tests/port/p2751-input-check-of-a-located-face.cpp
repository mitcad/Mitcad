// SPDX-License-Identifier: MIT
// Port patch 2751 (mitcad#2751, found under mitcad#2699): the offset's input
// check of a face placed by a location.
//
// A hemisphere of radius 10, its flat top open, its pole at the bottom the
// vertex of a degenerated edge, shelled 2 mm inside (OCCT's thick solid,
// the intersection and the arc join):
// - built about (30, 0, 0): the wall was right before and is the same;
// - built about the origin and placed by a location, turned 45 degrees about
//   the x axis (the pole with it) and moved to (30, 0, 0): refused before
//   with BRepOffset_BadNormalsOnGeometry ("Degenerated normal on input
//   data"). BRepOffset_MakeOffset::CheckInputData samples the sphere on a
//   grid of points without the face's location and allows a vanishing
//   derivative only at a degenerated edge's vertex, which it took with the
//   location: the pole was 30 mm from where the check looked for it.
// Expected: one valid solid, 2/3 pi (10^3 - 8^3) within 1e-6 relative, as
// the hemisphere built in place gives.

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRadius = 10.0;
constexpr double kWall   = 2.0;
constexpr double kPi     = 3.14159265358979323846;

// The hemisphere below z = 0 about (x, 0, 0), its flat top at z = 0.
TopoDS_Shape hemisphere(double x) {
  BRepPrimAPI_MakeSphere maker(gp_Ax2(gp_Pnt(x, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), kRadius, -0.5 * kPi,
                               0.0);
  return maker.Shape();
}

// The planar face of `shape`, as its explorer gives it (with its location).
TopoDS_Shape flat_top(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_Plane) {
      return it.Current();
    }
  }
  return TopoDS_Shape();
}

void check_wall(const char* label, const TopoDS_Shape& shape) {
  const TopoDS_Shape top = flat_top(shape);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  const double expected = 2.0 / 3.0 * kPi * (std::pow(kRadius, 3) - std::pow(kRadius - kWall, 3));
  for (const GeomAbs_JoinType join : {GeomAbs_Intersection, GeomAbs_Arc}) {
    const char* how = join == GeomAbs_Arc ? "arc" : "intersection";
    NCollection_List<TopoDS_Shape> open;
    open.Append(top);
    BRepOffsetAPI_MakeThickSolid maker;
    try {
      OCC_CATCH_SIGNALS
      maker.MakeThickSolidByJoin(shape, open, -kWall, 1e-6, BRepOffset_Skin, false, false, join, false);
    } catch (const Standard_Failure& failure) {
      std::fprintf(stderr, "%s, %s: the thick solid raised '%s'\n", label, how, failure.what());
      CHECK(false);
      continue;
    }
    CHECK(maker.IsDone());
    if (!maker.IsDone()) {
      std::fprintf(stderr, "%s, %s: the thick solid not done: error %d\n", label, how,
                   static_cast<int>(maker.MakeOffset().Error()));
      continue;
    }
    const TopoDS_Shape result = maker.Shape();
    CHECK(port::valid(result));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    const double v = port::volume_of(result);
    if (std::abs(v - expected) > 1e-6 * expected) {
      std::fprintf(stderr, "%s, %s: %.6f mm3, expected %.6f\n", label, how, v, expected);
    }
    CHECK(std::abs(v - expected) <= 1e-6 * expected);
  }
}

void test_hemisphere_placed_by_a_location() {
  const TopoDS_Shape origin = hemisphere(0.0);
  CHECK(port::valid(origin));
  gp_Trsf moved;
  moved.SetTranslation(gp_Vec(30, 0, 0));
  // (About x: about z the pole would stay where the move alone takes it.)
  gp_Trsf turned;
  turned.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)), 0.25 * kPi);
  check_wall("turned and moved", origin.Moved(TopLoc_Location(moved * turned)));
}

void test_hemisphere_built_in_place() {
  const TopoDS_Shape shape = hemisphere(30.0);
  CHECK(port::valid(shape));
  check_wall("in place", shape);
}

} // namespace

MITCAD_PORT_TEST("2751", test_hemisphere_placed_by_a_location);
MITCAD_PORT_TEST("2751", test_hemisphere_built_in_place);
