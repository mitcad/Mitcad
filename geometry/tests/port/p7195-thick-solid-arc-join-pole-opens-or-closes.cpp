// SPDX-License-Identifier: MIT
// Port patch 7195 (mitcad#7195): the thick solid with arc joins of a body
// with a pole across which it is not smooth. The offset opens there or
// closes. Where it opens, inwards at a dimple and outwards at a tip, a
// sphere about the pole closes it: inwards the offset, which is negative,
// was the sphere's radius, and the thick solid raised
// Standard_ConstructionError. Where it closes, inwards at a tip and outwards
// at a dimple, it is cut where it crosses the axis: outwards it was not cut
// and got a sphere on top, so that the wall ran through itself. A pole along
// U: the cut was not carried to the face's edges, which go by V. And a face
// with a pole at both ends: the cut of the second read the surface that the
// first had cut as an offset, and crashed.
//
// The body is that of p7152-thick-solid-arc-join-offset-cut-at-its-apex.cpp:
// a solid of revolution whose top is the revolution of a Bezier profile
// leaving the axis eps radians from square to it, a dimple where eps is
// negative, down to a cylinder of radius 20 and the bottom on z = 0; the
// thick solid 2 inside or outside (Skin, tolerance 1e-6, arc joins), the
// bottom removed. The top is a surface of revolution, whose pole is an iso
// in V, or the same as a C1 rational B-spline with its pole along U.
//
// Each: done, valid, one solid, the volume that of the profile and its
// offset (with the arc round the dimple's point) turned about the axis, the
// wall on the axis from the pole to where its offset meets the axis. And the
// whole offset inwards of a lens, one face with a tip at both ends, and a
// block's wall outside with a drilled hole, whose offset closes at the hole's
// cone.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <Bnd_Box.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Circle.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Solid.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// The top's profile from the axis to the rim: a cubic Bezier curve.
NCollection_Array1<gp_Pnt> profile(double eps) {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = gp_Pnt(0.0, 0.0, 10.0);
  poles(2) = gp_Pnt(6.0, 0.0, 10.0 - 6.0 * std::tan(eps));
  poles(3) = gp_Pnt(14.0, 0.0, 9.0);
  poles(4) = gp_Pnt(20.0, 0.0, 7.0);
  return poles;
}

TopoDS_Shape pole_body(double eps) {
  const gp_Pnt top(0.0, 0.0, 10.0), foot(0.0, 0.0, 0.0), corner(20.0, 0.0, 0.0), rim(20.0, 0.0, 7.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(new Geom_BezierCurve(profile(eps))).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(rim, corner).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(corner, foot).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(foot, top).Edge());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakeRevol(face, gp_Ax1(foot, gp::DZ()), 2.0 * test::kPi).Shape();
}

double highest(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  double x0, y0, z0, x1, y1, z1;
  box.Get(x0, y0, z0, x1, y1, z1);
  return z1;
}

// The same body, its top one rational B-spline: a circle as a C1 curve times
// the profile's poles (exact), the profile along U.
TopoDS_Shape spline_pole_body(double eps) {
  const occ::handle<Geom_BSplineCurve> circle =
      GeomConvert::CurveToBSplineCurve(new Geom_Circle(gp_Ax2(gp::Origin(), gp::DZ()), 1.0), Convert_RationalC1);
  if (circle->IsPeriodic()) {
    circle->SetNotPeriodic();
  }
  const NCollection_Array1<gp_Pnt> along = profile(eps);
  const int n = circle->NbPoles();
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, n);
  NCollection_Array2<double> weights(1, 4, 1, n);
  for (int i = 1; i <= 4; ++i) {
    for (int j = 1; j <= n; ++j) {
      const gp_Pnt on = circle->Pole(j);
      poles(i, j) = gp_Pnt(along(i).X() * on.X(), along(i).X() * on.Y(), along(i).Z());
      weights(i, j) = circle->Weight(j);
    }
  }
  NCollection_Array1<double> ends(1, 2);
  NCollection_Array1<int> four(1, 2);
  ends(1) = 0.0;
  ends(2) = 1.0;
  four.Init(4);
  const occ::handle<Geom_BSplineSurface> top =
      new Geom_BSplineSurface(poles, weights, ends, circle->Knots(), four, circle->Multiplicities(), 3, circle->Degree());
  BRepBuilderAPI_Sewing sewing(1e-5);
  sewing.Add(BRepBuilderAPI_MakeFace(top, 1e-7).Face());
  for (TopExp_Explorer f(pole_body(eps), TopAbs_FACE); f.More(); f.Next()) {
    if (highest(f.Current()) < 7.1) {
      sewing.Add(f.Current());
    }
  }
  sewing.Perform();
  TopExp_Explorer shell(sewing.SewedShape(), TopAbs_SHELL);
  CHECK(shell.More());
  if (!shell.More()) {
    return TopoDS_Shape();
  }
  TopoDS_Solid solid = BRepBuilderAPI_MakeSolid(TopoDS::Shell(shell.Current())).Solid();
  BRepLib::OrientClosedSolid(solid);
  return solid;
}

TopAbs_State state_on_axis(const TopoDS_Shape& solid, double z) {
  BRepClass3d_SolidClassifier classifier(solid, gp_Pnt(0.0, 0.0, z), 1e-7);
  return classifier.State();
}

// The thick solid `offset` (inside where negative) of `body`, its face on
// z = 0 removed: one valid solid of `volume`, its wall on the axis from the
// pole at z = 10 to `apex`.
void check_wall(const char* what, const TopoDS_Shape& body, double offset, double volume, double apex) {
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  NCollection_List<TopoDS_Shape> removed;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    if (highest(f.Current()) < 1e-6) {
      removed.Append(f.Current());
    }
  }
  CHECK(removed.Extent() == 1);
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, removed, offset, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Arc);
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
  std::printf("%s: %d faces, volume %.4f, largest tolerance %.2g\n", what, port::count_of(result, TopAbs_FACE), v,
              port::max_tolerance(result));
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(std::abs(v - volume) < 0.02);
  const double out = offset < 0.0 ? -0.01 : 0.01;
  CHECK(state_on_axis(result, apex - out) == TopAbs_IN);
  CHECK(state_on_axis(result, apex + out) == TopAbs_OUT);
  CHECK(state_on_axis(result, 10.0 + out) == TopAbs_IN);
  CHECK(state_on_axis(result, 10.0 - out) == TopAbs_OUT);
}

void test_dimple_inwards_at_0_011() {
  check_wall("a dimple of 0.011 rad, inside", pole_body(-0.011), -2.0, 3818.5600, 8.0);
}

void test_dimple_inwards_at_0_05() {
  check_wall("a dimple of 0.05 rad, inside", pole_body(-0.05), -2.0, 3822.3292, 8.0);
}

void test_dimple_inwards_at_0_3() {
  check_wall("a dimple of 0.3 rad, inside", pole_body(-0.3), -2.0, 3852.1111, 8.0);
}

void test_dimple_outwards() {
  check_wall("a dimple of 0.3 rad, outside", pole_body(-0.3), 2.0, 4863.8120, 12.07919);
}

void test_tip_outwards() {
  check_wall("a tip of 0.05 rad, outside", pole_body(0.05), 2.0, 4825.5950, 12.0);
}

void test_pole_along_u_cut() {
  check_wall("a tip of 0.05 rad along U, inside", spline_pole_body(0.05), -2.0, 3813.0381, 7.99747);
}

void test_pole_along_u_opened() {
  check_wall("a dimple of 0.05 rad along U, inside", spline_pole_body(-0.05), -2.0, 3822.3292, 8.0);
}

// The Bezier profile (0, 10), (12, 9), (12, 1), (0, 0) turned about the axis,
// offset 1 inwards.
void test_lens_with_two_poles() {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = gp_Pnt(0.0, 0.0, 10.0);
  poles(2) = gp_Pnt(12.0, 0.0, 9.0);
  poles(3) = gp_Pnt(12.0, 0.0, 1.0);
  poles(4) = gp_Pnt(0.0, 0.0, 0.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(new Geom_BezierCurve(poles)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(poles(4), poles(1)).Edge());
  const TopoDS_Shape lens = BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(),
                                                  gp_Ax1(gp::Origin(), gp::DZ()), 2.0 * test::kPi)
                                .Shape();
  CHECK(port::valid(lens));
  BRepOffsetAPI_MakeOffsetShape maker;
  try {
    OCC_CATCH_SIGNALS
    maker.PerformByJoin(lens, -1.0, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Arc);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the lens: the offset raised '%s'\n", failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return;
  }
  const double v = port::volume_of(maker.Shape());
  std::printf("the lens: volume %.4f\n", v);
  CHECK(port::valid(maker.Shape()));
  CHECK(std::abs(v - 1001.0037) < 0.02);
}

// A block 20 x 20 x 20 with a hole of radius 4 from its top, 6 deep, and a
// cone's tip 2 deeper: the wall 1 outside, the hole narrower by 1.
void test_drilled_hole_outwards() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-10.0, -10.0, 0.0), 20.0, 20.0, 20.0).Shape();
  const gp_Ax2 top(gp_Pnt(0.0, 0.0, 20.0), gp::DZ().Reversed());
  const gp_Ax2 end(gp_Pnt(0.0, 0.0, 14.0), gp::DZ().Reversed());
  const TopoDS_Shape bored = BRepAlgoAPI_Cut(block, BRepPrimAPI_MakeCylinder(top, 4.0, 6.0).Shape()).Shape();
  TopoDS_Shape body = BRepAlgoAPI_Cut(bored, BRepPrimAPI_MakeCone(end, 4.0, 0.0, 2.0).Shape()).Shape();
  for (TopExp_Explorer solid(body, TopAbs_SOLID); solid.More(); solid.Next()) {
    body = solid.Current();
    break;
  }
  CHECK(port::valid(body));
  NCollection_List<TopoDS_Shape> removed;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    if (highest(f.Current()) < 1e-6) {
      removed.Append(f.Current());
    }
  }
  CHECK(removed.Extent() == 1);
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, removed, 1.0, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Arc);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the drilled block: the thick solid raised '%s'\n", failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return;
  }
  const double v = port::volume_of(maker.Shape());
  std::printf("the drilled block: volume %.4f\n", v);
  CHECK(port::valid(maker.Shape()));
  CHECK(std::abs(v - 2263.9320) < 0.02);
}

} // namespace

MITCAD_PORT_TEST("7195", test_dimple_inwards_at_0_011);
MITCAD_PORT_TEST("7195", test_dimple_inwards_at_0_05);
MITCAD_PORT_TEST("7195", test_dimple_inwards_at_0_3);
MITCAD_PORT_TEST("7195", test_dimple_outwards);
MITCAD_PORT_TEST("7195", test_tip_outwards);
MITCAD_PORT_TEST("7195", test_pole_along_u_cut);
MITCAD_PORT_TEST("7195", test_pole_along_u_opened);
MITCAD_PORT_TEST("7195", test_lens_with_two_poles);
MITCAD_PORT_TEST("7195", test_drilled_hole_outwards);
