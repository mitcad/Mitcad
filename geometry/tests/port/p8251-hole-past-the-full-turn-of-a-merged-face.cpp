// SPDX-License-Identifier: MIT
// Port patch 8251 (W-251): the face merge leaves the holes of a face where they are
// inside its border when it repairs the face after merging its edges.
//
// The repair (ShapeFix_Wire::FixShifted) moves each wire of a face on a closed
// surface into the surface's first period by itself. Two pieces of a tube end to
// end, open along a slit, have a side from 1 to 7 rad. A window in it at 6.4 rad was
// moved a turn back, out of the border, and the body was not valid.
//
// Beside the case: windows on both sides of the full turn; across the two pieces' joint
// and in one of them; the second piece's surface starting at another angle, where the
// merge has to bring the two together. A second geometry, closed both ways: two bent
// round bars, one end in the other, that dip 2e-7 mm into a thin block, which leaves a
// hole of 0.0001 by 0.0013 mm in their merged side, past the full turn of the bar's
// circle. Another caller: SimplifyResult of the boolean.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kOuter  = 10.0; // mm, the tube's radii
constexpr double kInner  = 9.0;
constexpr double kHeight = 10.0; // mm, of one piece
constexpr double kFrom   = 1.0;  // rad, where the side starts
constexpr double kSpan   = 6.0;  // rad
constexpr double kWide   = 3.0;  // mm, the window
constexpr double kHigh   = 4.0;
constexpr double kBend   = 39.0;   // mm, the bent bars' radius, of 1 mm round
constexpr double kThin   = 1.0e-4; // mm, the block's thickness and the bars' overlap
constexpr double kDip    = 2.0e-7; // mm, of the bars into the block

TopoDS_Shape joined(const TopoDS_Shape& first, const TopoDS_Shape& second, const TopoDS_Shape& third = TopoDS_Shape()) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(first);
  tools.Append(second);
  if (!third.IsNull()) {
    tools.Append(third);
  }
  BRepAlgoAPI_Fuse fuse;
  fuse.SetArguments(objects);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.Build();
  CHECK(fuse.IsDone());
  return fuse.IsDone() ? fuse.Shape() : TopoDS_Shape();
}

TopoDS_Shape turned(const TopoDS_Shape& shape, const gp_Ax1& axis, double angle) {
  gp_Trsf turn;
  turn.SetRotation(axis, angle);
  return BRepBuilderAPI_Transform(shape, turn, true).Shape();
}

// A piece of the tube from the height z on, its circles' own zero at the angle `zero`
TopoDS_Shape piece(double z, double zero) {
  const gp_Ax2 at(gp_Pnt(0.0, 0.0, z), gp::DZ(), gp_Dir(std::cos(zero), std::sin(zero), 0.0));
  double       from = kFrom - zero;
  if (from < 0.0) {
    from += 2.0 * kPi;
  }
  const auto point = [&](double radius, double angle) {
    return gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), z);
  };
  BRepBuilderAPI_MakeWire outline;
  outline.Add(BRepBuilderAPI_MakeEdge(gp_Circ(at, kOuter), from, from + kSpan).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(point(kOuter, kFrom + kSpan), point(kInner, kFrom + kSpan)).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(gp_Circ(at, kInner), from, from + kSpan).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(point(kInner, kFrom), point(kOuter, kFrom)).Edge());
  CHECK(outline.IsDone());
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0.0, 0.0, kHeight)).Shape();
}

// What a window takes from the tube
double window_volume() {
  const auto area = [](double radius) {
    const double half = 0.5 * kWide;
    return half * std::sqrt(radius * radius - half * half) + radius * radius * std::asin(half / radius);
  };
  return kHigh * (area(kOuter) - area(kInner));
}

void check(const char* what, const TopoDS_Shape& shape, int faces, double expected) {
  const bool   valid  = port::valid(shape);
  const int    solids = port::count_of(shape, TopAbs_SOLID);
  const int    has    = port::count_of(shape, TopAbs_FACE);
  const double volume = port::volume_of(shape);
  std::printf("%s: %d solids, %d faces, valid %d, volume %.5f of %.5f\n", what, solids, has, valid ? 1 : 0, volume,
              expected);
  CHECK(valid);
  CHECK(solids == 1);
  CHECK(has == faces);
  CHECK(std::abs(volume - expected) <= 1.0e-3);
}

TopoDS_Shape merged(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  unify.Build();
  return unify.Shape();
}

void check_window(double angle, double low, double zero) {
  const TopoDS_Shape window =
      turned(BRepPrimAPI_MakeBox(gp_Pnt(5.0, -0.5 * kWide, low), 10.0, kWide, kHigh).Shape(), gp::OZ(), angle);
  const TopoDS_Shape tube = BRepAlgoAPI_Cut(joined(piece(0.0, 0.0), piece(kHeight, zero)), window).Shape();
  CHECK(port::valid(tube));
  char what[100];
  std::snprintf(what, sizeof(what), "window at %.4f rad from %.0f mm on, the upper piece's zero at %.1f", angle, low,
                zero);
  // The two round sides, the slit's, the ends and the window's four
  check(what, merged(tube), 10,
        kSpan * (kOuter * kOuter - kInner * kInner) * kHeight - window_volume());
}

void test_window_past_the_full_turn() {
  for (const double angle : {6.4, 6.6}) {
    check_window(angle, 3.0, 0.0);
    check_window(angle, 8.0, 0.0);
  }
}

void test_window_on_either_side_of_the_full_turn() {
  for (const double angle : {4.0, 2.0 * kPi - 0.01, 2.0 * kPi + 0.01}) {
    check_window(angle, 8.0, 0.0);
  }
}

void test_pieces_whose_surfaces_start_apart() {
  for (const double zero : {0.5, 2.5, 5.0}) {
    for (const double angle : {2.0, 6.4}) {
      check_window(angle, 8.0, zero);
      check_window(angle, 13.0, zero);
    }
  }
}

// A round bar of radius 1 bent about the axis along y at z = kBend, its lowest line at
// z = 0, its circle's start 0.5 rad beside it
TopoDS_Shape bent_bar(double from, double to) {
  const gp_Ax1       axis(gp_Pnt(0.0, 0.0, kBend), gp::DY());
  const gp_Ax2       at(gp_Pnt(0.0, 0.0, 1.0), gp::DX(), gp_Dir(0.0, std::sin(0.5), -std::cos(0.5)));
  const TopoDS_Edge  circle = BRepBuilderAPI_MakeEdge(gp_Circ(at, 1.0)).Edge();
  const TopoDS_Shape disc   = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(circle).Wire(), true).Face();
  return BRepPrimAPI_MakeRevol(turned(disc, axis, from), axis, to - from).Shape();
}

void test_bent_bars_that_dip_into_a_thin_block() {
  const double       half  = 0.5 * kThin / kBend;
  const TopoDS_Shape one   = bent_bar(-0.3, half);
  const TopoDS_Shape two   = bent_bar(-half, 0.3);
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-4.0, -2.0, kDip - kThin), 8.0, 6.0, kThin).Shape();
  const TopoDS_Shape whole = joined(one, two, block);
  CHECK(port::valid(whole));
  const double volume = kPi * (kBend - 1.0) * 0.6 + 8.0 * 6.0 * kThin;
  check("bent bars on a thin block", merged(whole), 9, volume);

  BRepAlgoAPI_Fuse               fuse;
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(one);
  tools.Append(two);
  tools.Append(block);
  fuse.SetArguments(objects);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.Build();
  CHECK(fuse.IsDone());
  if (fuse.IsDone()) {
    fuse.SimplifyResult();
    check("the same, the boolean's own merge", fuse.Shape(), 9, volume);
  }
}

} // namespace

MITCAD_PORT_TEST("8251", test_window_past_the_full_turn);
MITCAD_PORT_TEST("8251", test_window_on_either_side_of_the_full_turn);
MITCAD_PORT_TEST("8251", test_pieces_whose_surfaces_start_apart);
MITCAD_PORT_TEST("8251", test_bent_bars_that_dip_into_a_thin_block);
