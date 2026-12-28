// SPDX-License-Identifier: MIT
// Port patch 5056 (mitcad#5056): the thick solid with arc joins of a body
// with a face that ends in an apex (a degenerated edge) across which it is
// smooth within a fraction of a degree. The offset of that apex is a curve
// a few micrometres long round the apex's offset point (the normals turn
// by twice the face's angle there, times the offset), shorter than 2 % of
// the offset, so BRepOffset_Offset::Init takes no apex there (patch 2143);
// BRepOffset_MakeOffset::CorrectConicalFaces took it for the circle of a
// cone's apex and put a sphere there whose radius was the offset, negative
// inwards: BRepLib::SameParameter on its edge raised
// Standard_ConstructionError without a message. With the patch the edge is
// a point (its vertex's tolerance widened to the curve) and no sphere is
// put there.
//
// The case of the `.f3d` import: a boss's end face rounded with 25 where
// the rounding's contact line folds over; the stored body trims the fold
// with a three-sided B-spline patch below the two rolling-ball pieces of
// each long edge, its apex smooth within about 1e-4 rad; shelled 2 inside
// with rounded joins, a plane face removed. Here, without the design: a
// solid of revolution whose top is the revolution of a Bezier profile
// leaving the axis eps from square to it (a pole with the same turn of the
// normals), the cylinder side and the bottom; the thick solid 2 inside
// (BRepOffsetAPI_MakeThickSolid, Skin, tolerance 1e-6, arc joins), the bottom
// removed. Done, valid, one solid of 5 faces (the top and the side, their
// offsets, the wall's end on the removed bottom), inside the wall on the axis
// 1.95 below the top and outside it 2.05 below; the volume that of the profile
// and its offset turned about the axis, 3816.70 at eps 0.009, just within the
// patch's limit. Before the patch: Standard_ConstructionError.
//
// And at 0.011 rad, just past the patch's limit of 2 % of the offset, where
// the offset is cut at the axis instead (patches 2143 and 7152): the same,
// volume 3816.52 (the profile and its offset turned about the axis). Before
// patch 7152: "GeomAdaptor_Surface::EvalD0: evaluation failed". Wider poles
// are in p7152-thick-solid-arc-join-offset-cut-at-its-apex.cpp.

#include <cmath>
#include <cstdio>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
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

constexpr double kWall = 2.0;

// The solid of revolution about +Z: the top the revolution of a Bezier
// profile from (0, 0, 10) leaving the axis `eps` radians from square to it,
// down to (20, 0, 7); the side a cylinder of radius 20 down to z = 0; the
// bottom on z = 0.
TopoDS_Shape pole_body(double eps) {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = gp_Pnt(0.0, 0.0, 10.0);
  poles(2) = gp_Pnt(6.0, 0.0, 10.0 - 6.0 * std::tan(eps));
  poles(3) = gp_Pnt(14.0, 0.0, 9.0);
  poles(4) = gp_Pnt(20.0, 0.0, 7.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(new Geom_BezierCurve(poles)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(20.0, 0.0, 7.0), gp_Pnt(20.0, 0.0, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(20.0, 0.0, 0.0), gp_Pnt(0.0, 0.0, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(0.0, 0.0, 10.0)).Edge());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakeRevol(face, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()), 2.0 * test::kPi).Shape();
}

TopAbs_State state_at(const TopoDS_Shape& solid, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(solid, gp_Pnt(x, y, z), 1e-7);
  return classifier.State();
}

void check_pole(double eps, double volume) {
  const TopoDS_Shape body = pole_body(eps);
  CHECK(port::valid(body));
  NCollection_List<TopoDS_Shape> removed;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(f.Current(), box, false, false);
    double x0, y0, zmin, x1, y1, zmax;
    box.Get(x0, y0, zmin, x1, y1, zmax);
    if (zmax < 1e-6) {
      removed.Append(f.Current());
    }
  }
  CHECK(removed.Extent() == 1);
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, removed, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Arc);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "eps %g: the thick solid raised '%s'\n", eps, failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::printf("eps %g: not done\n", eps);
    return;
  }
  const TopoDS_Shape& result = maker.Shape();
  const double v = port::volume_of(result);
  std::printf("eps %g: %d faces, volume %.4f\n", eps, port::count_of(result, TopAbs_FACE), v);
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == 5);
  CHECK(std::abs(v - volume) < 0.02);
  CHECK(state_at(result, 0.0, 0.0, 8.05) == TopAbs_IN);
  CHECK(state_at(result, 0.0, 0.0, 7.95) == TopAbs_OUT);
  CHECK(state_at(result, 0.0, 0.0, 5.0) == TopAbs_OUT);
  CHECK(state_at(result, 19.0, 0.0, 3.0) == TopAbs_IN);
}

// The pole's offset curve goes 4 eps from its vertex: 0.036 is just within
// the patch's limit, 2 % of the offset (0.04), and a point.
void test_pole_just_within_the_limit() {
  check_pole(0.009, 3816.70);
}

void test_pole_just_past_the_limit() {
  check_pole(0.011, 3816.52);
}

} // namespace

MITCAD_PORT_TEST("5056", test_pole_just_within_the_limit);
MITCAD_PORT_TEST("5056", test_pole_just_past_the_limit);
