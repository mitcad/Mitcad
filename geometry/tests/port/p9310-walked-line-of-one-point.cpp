// SPDX-License-Identifier: MIT
// Port patch 9310 (W-1310): a walk that goes a hair out and comes back to its first point has
// one point left when its ends are put on the border, and is no line of the section.
//
// Two bent tubes of radius 1 (tori bent to 38 mm), one across the other at 45 degrees and bent
// the other way, 5e-9 mm apart, with exact tolerances. The side of each is two faces. The border
// of the first goes through the place where they touch and cross, that of the second passes
// 0.0013 mm beside it. Common ended in a segmentation fault.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The part of a torus in two boxes that meet in the plane of its bend, joined again: its side
// is two faces.
TopoDS_Shape in_halves(const gp_Ax2& place, const gp_Pnt& corner, const gp_Pnt& beyond, double dx, double dy) {
  const TopoDS_Shape whole = BRepPrimAPI_MakeTorus(place, 38.0, 1.0).Shape();
  const TopoDS_Shape one   = BRepAlgoAPI_Common(whole, BRepPrimAPI_MakeBox(corner, dx, dy, 6.0).Shape()).Shape();
  const TopoDS_Shape other = BRepAlgoAPI_Common(whole, BRepPrimAPI_MakeBox(beyond, dx, dy, 6.0).Shape()).Shape();
  return BRepAlgoAPI_Fuse(one, other).Shape();
}

// Along x and bent downwards, its border through the place on top.
TopoDS_Shape first_in_halves() {
  return in_halves(gp_Ax2(gp_Pnt(0.0, 0.0, -38.0), gp::DY(), gp::DX()), gp_Pnt(-5.0, -2.0, -3.0), gp_Pnt(-5.0, 0.0, -3.0),
                   10.0, 2.0);
}

// Along y and bent upwards, its border `beside` mm from the place below, turned about the
// vertical and `higher` mm up.
TopoDS_Shape second_in_halves(double degrees, double higher, double beside) {
  const TopoDS_Shape tube = in_halves(gp_Ax2(gp_Pnt(0.0, 0.0, 38.0), gp::DX(), gp::DZ()), gp_Pnt(-2.0, -4.0, -3.0),
                                      gp_Pnt(0.0, -4.0, -3.0), 2.0, 8.0);
  gp_Trsf            roll, turn, up;
  roll.SetRotation(gp_Ax1(gp::Origin(), gp::DY()), beside);
  turn.SetRotation(gp_Ax1(gp::Origin(), gp::DZ()), degrees * std::acos(-1.0) / 180.0);
  up.SetTranslation(gp_Vec(0.0, 0.0, higher));
  return BRepBuilderAPI_Transform(tube, up * turn * roll, true).Shape();
}

void check_volume(const char* what, const TopoDS_Shape& shape, double expected) {
  const bool   is_valid = port::valid(shape);
  const double volume   = shape.IsNull() ? 0.0 : port::volume_of(shape);
  if (!is_valid || std::abs(volume - expected) > 1.0e-3) {
    std::printf("%s: %.4f of %.4f mm3, %s\n", what, volume, expected, is_valid ? "valid" : "NOT VALID");
  }
  CHECK(is_valid);
  CHECK(std::abs(volume - expected) <= 1.0e-3);
}

// The second tube as the object is the reported operation.
void test_reported_row() {
  constexpr double   in_common = 7.5354;
  const TopoDS_Shape first = first_in_halves(), second = second_in_halves(45.0, 5.0e-9, 0.0013);
  check_volume("common, the second tube first", BRepAlgoAPI_Common(second, first).Shape(), in_common);
  check_volume("common, the first tube first", BRepAlgoAPI_Common(first, second).Shape(), in_common);
  check_volume("the second tube cut", BRepAlgoAPI_Cut(second, first).Shape(), port::volume_of(second) - in_common);
}

// The fault is a crash, so these only have to come to an end: of rows with borders so close not
// every Common is right, for other reasons.
void test_rows_beside_it() {
  struct Row {
    double degrees, higher, beside;
    bool   as_spline;
  };
  const TopoDS_Shape first = first_in_halves();
  for (const Row& row : {Row{45.0, 5.0e-9, 0.0012, false}, Row{45.0, 5.0e-9, 0.0014, false}, Row{45.0, 1.0e-9, 0.0013, false},
                         Row{45.0, 2.0e-8, 0.0013, false}, Row{0.0, 5.0e-9, 0.0013, false}, Row{45.0, 5.0e-9, 0.0013, true}}) {
    const TopoDS_Shape tube   = second_in_halves(row.degrees, row.higher, row.beside);
    const TopoDS_Shape second = row.as_spline ? BRepBuilderAPI_NurbsConvert(tube, true).Shape() : tube;
    const TopoDS_Shape common = BRepAlgoAPI_Common(second, first).Shape();
    std::printf("%s%.0f degrees, %.0e mm apart, %g mm beside: common %.4f mm3\n", row.as_spline ? "B-spline, " : "", row.degrees,
                row.higher, row.beside, common.IsNull() ? 0.0 : port::volume_of(common));
  }
}

} // namespace

MITCAD_PORT_TEST("9310", test_reported_row);
MITCAD_PORT_TEST("9310", test_rows_beside_it);
