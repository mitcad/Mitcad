// SPDX-License-Identifier: MIT
// Port patch 7784 (mitcad#7784): single walls of ruled lofts in eight smooth
// faces, both flat ends taken away, that were lost one by one. One wall for
// each cause:
//
// - a nearly round outline up to a small, turned one, arc join, 0.607 inside.
//   Its faces were enlarged at C1 across their seams, where their offsets had
//   a crease then. A section's curve on one of them jumped there to a fifth of
//   the seam's length, and the corner put on it was on no edge. The walls that
//   came out had edges a thousandth wide;
// - a rounded rectangle up to a circle, 30 times as large, arc join. A seam was
//   run on after the curve its second face had had, read past its end: 0.13 off;
// - the same, 3 times as large, sharp join. A seam's curve on its second face
//   was not found and kept to its own pace (port patch 7490 mends this one).
//
// The volumes expected are those of the OCCT lab, integrated to 1e-6; here the
// mesh is measured.

#include <cmath>
#include <cstdio>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_Mode.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// A circle's arc as a rational quadratic.
TopoDS_Edge arc(double x, double y, double z, double radius, double from, double to) {
  const double half = 0.5 * (to - from);
  const double middle = 0.5 * (from + to);
  NCollection_Array1<gp_Pnt> poles(1, 3);
  poles(1) = gp_Pnt(x + radius * std::cos(from), y + radius * std::sin(from), z);
  poles(2) = gp_Pnt(x + radius * std::cos(middle) / std::cos(half), y + radius * std::sin(middle) / std::cos(half), z);
  poles(3) = gp_Pnt(x + radius * std::cos(to), y + radius * std::sin(to), z);
  NCollection_Array1<double> weights(1, 3);
  weights(1) = weights(3) = 1.0;
  weights(2) = std::cos(half);
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 1.0;
  NCollection_Array1<int> mults(1, 2);
  mults(1) = mults(2) = 3;
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, weights, knots, mults, 2);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

// A rectangle with round corners: x, y the corners' centres, r their radius.
TopoDS_Wire outline(double x, double y, double r, double z, double degrees = 0.0) {
  BRepBuilderAPI_MakeWire wire;
  wire.Add(arc(x, -y, z, r, -kPi / 2.0, 0.0));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(x + r, -y, z), gp_Pnt(x + r, y, z)).Edge());
  wire.Add(arc(x, y, z, r, 0.0, kPi / 2.0));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(x, y + r, z), gp_Pnt(-x, y + r, z)).Edge());
  wire.Add(arc(-x, y, z, r, kPi / 2.0, kPi));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-x - r, y, z), gp_Pnt(-x - r, -y, z)).Edge());
  wire.Add(arc(-x, -y, z, r, kPi, 1.5 * kPi));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-x, -y - r, z), gp_Pnt(x, -y - r, z)).Edge());
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), degrees * kPi / 180.0);
  return TopoDS::Wire(BRepBuilderAPI_Transform(wire.Wire(), turn, true).Shape());
}

// A circle in eight pieces that run in one proportion to the pieces of the
// outline (28, 9, 4): the faces between them go on smoothly in each other.
TopoDS_Wire circle(double radius, double z) {
  const double corner = 4.0 * std::sqrt(2.0);
  double low = 0.0;
  double high = 1.0 / 56.0;
  for (int i = 0; i < 60; ++i) {
    const double c = 0.5 * (low + high);
    const double sum = std::asin(56.0 * c) + std::asin(18.0 * c) + 2.0 * std::asin(corner * c);
    (sum > kPi / 2.0 ? high : low) = c;
  }
  const double half_long = std::asin(56.0 * low);
  const double half_short = std::asin(18.0 * low);
  const double half_corner = std::asin(corner * low);
  BRepBuilderAPI_MakeWire wire;
  double at = -half_short - 2.0 * half_corner;
  for (const double half :
       {half_corner, half_short, half_corner, half_long, half_corner, half_short, half_corner, half_long}) {
    wire.Add(arc(0.0, 0.0, z, radius, at, at + 2.0 * half));
    at += 2.0 * half;
  }
  return wire.Wire();
}

double mesh_volume(const TopoDS_Shape& shape, double deflection) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, true, false).Shape();
  const BRepMesh_IncrementalMesh mesh(copy, deflection, false, 5.0 * kPi / 180.0);
  GProp_GProps props;
  BRepGProp::VolumeProperties(copy, props, false, false, true);
  return props.Mass();
}

// The wall `thickness` inside the loft between the two wires, both ends open.
void check_wall(const char* what, const TopoDS_Wire& foot, const TopoDS_Wire& end, double thickness,
                GeomAbs_JoinType join, double expected, double widest_allowed) {
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(foot);
  loft.AddWire(end);
  loft.Build();
  CHECK(loft.IsDone());
  if (!loft.IsDone()) {
    return;
  }
  const TopoDS_Shape body = loft.Shape();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 10);
  NCollection_List<TopoDS_Shape> open;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box);
    if (box.CornerMax().Z() - box.CornerMin().Z() < 0.1) {
      open.Append(f.Current());
    }
  }
  CHECK(open.Extent() == 2);
  TopoDS_Shape made;
  try {
    OCC_CATCH_SIGNALS
    BRepOffsetAPI_MakeThickSolid maker;
    maker.MakeThickSolidByJoin(body, open, -thickness, 1.0e-6, BRepOffset_Skin, false, false, join);
    if (maker.IsDone()) {
      made = maker.Shape();
    }
  } catch (const Standard_Failure& failure) {
    std::printf("%s, wall %g: %s\n", what, thickness, failure.what());
  }
  CHECK(!made.IsNull());
  if (made.IsNull()) {
    return;
  }
  const double volume = mesh_volume(made, 0.003 * thickness);
  const double widest = port::max_tolerance(made);
  std::printf("%s, %s join, wall %g: valid %d, faces %d, widest %.2g, volume %.7g of %.7g\n", what,
              join == GeomAbs_Arc ? "arc" : "sharp", thickness, port::valid(made) ? 1 : 0,
              port::count_of(made, TopAbs_FACE), widest, volume, expected);
  CHECK(port::valid(made));
  // The loft's eight faces, their offsets and the two ends.
  CHECK(port::count_of(made, TopAbs_FACE) == 18);
  CHECK(widest < widest_allowed);
  CHECK(std::abs(volume - expected) < 1.0e-3 * expected);
  CHECK(port::valid(body));
}

void test_arc_wall_whose_sections_cross_smooth_seams() {
  const TopoDS_Wire foot = outline(2.0, 1.0, 14.0, 2.0);
  const TopoDS_Wire end = outline(0.3, 0.15, 2.1, 10.0, 10.0);
  // (5e-6 wide at most; without the patch 0.607 gave no wall, and 0.6 one with
  // edges a thousand times as wide)
  check_wall("nearly round", foot, end, 0.607, GeomAbs_Arc, 510.545, 1.0e-4);
  check_wall("nearly round", foot, end, 0.6, GeomAbs_Arc, 505.065, 1.0e-4);
}

void test_arc_wall_of_a_large_loft_to_a_circle() {
  // (0.134 wide without the patch)
  check_wall("30 times to a circle", outline(840.0, 270.0, 120.0, 2.0), circle(571.5, 542.0), 60.0, GeomAbs_Arc,
             1.44275e8, 5.0e-3);
}

void test_sharp_wall_of_a_larger_loft_to_a_circle() {
  check_wall("3 times to a circle", outline(84.0, 27.0, 12.0, 2.0), circle(57.15, 56.0), 6.0, GeomAbs_Intersection,
             144275.0, 1.0e-3);
}

} // namespace

MITCAD_PORT_TEST("7784", test_arc_wall_whose_sections_cross_smooth_seams);
MITCAD_PORT_TEST("7784", test_arc_wall_of_a_large_loft_to_a_circle);
MITCAD_PORT_TEST("7784", test_sharp_wall_of_a_larger_loft_to_a_circle);
