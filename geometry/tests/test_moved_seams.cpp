// SPDX-License-Identifier: MIT
// Joins and cuts whose tool lies on a face of revolution across the face's
// seam (mitcad#3678, GitHub mitcad/Mitcad#1264).
//
// The body is a vase: a spline profile from (100, 0, 0) through (91.8, 0,
// 59.2) and (63.4, 0, 109.8) to (56, 0, 150), closed by lines to the Z
// axis, revolved a full turn about Z. Its side is one face on a surface of
// revolution whose seam lies in the half plane y = 0, x > 0 (the profile).
//
// The rib is what a box 30 wide on the -Y side (x from -15 to 15, z from
// 40 to 110) has between the vase and a cylinder 110 in radius about Z:
// its foot is a piece of the vase's side, on the side's own surface, a
// quarter turn from the seam. Turned about Z onto the seam (a Circular
// Pattern's copy of an emboss or rib a quarter turn from it), its foot
// lies on the vase's side across the seam, and the join was refused ("the
// tool body runs along a curved face of the body right on its seam"). The
// join must be one valid solid of the vase's and the rib's volume, as it
// is a quarter turn from the seam; so must the join of all four ribs at
// once (the copies of a pattern built once). The pocket (what the box has
// between the vase's side and a cylinder 50 in radius) turned onto the
// seam and cut must take its own volume from the vase.

#include <cmath>
#include <cstdio>
#include <exception>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <NCollection_HArray1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/query.hpp"

namespace {

namespace g = mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;

// The vase (above).
TopoDS_Shape vase() {
  const double xz[4][2] = {{100.0, 0.0}, {91.81420013979036, 59.242236873623824},
                           {63.395662581789665, 109.82189665105098}, {56.0, 150.0}};
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, 4);
  for (int i = 0; i < 4; ++i) {
    points->SetValue(i + 1, gp_Pnt(xz[i][0], 0.0, xz[i][1]));
  }
  GeomAPI_Interpolate interpolate(points, false, 1e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(interpolate.Curve()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(56.0, 0.0, 150.0), gp_Pnt(0.0, 0.0, 150.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 150.0), gp_Pnt(0.0, 0.0, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(100.0, 0.0, 0.0)).Edge());
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakeRevol(profile, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0))).Shape();
}

// What the box on the -Y side has between the vase's side and a cylinder
// about Z of `outer` radius (the rib, 110) or between a cylinder of
// `inner` radius and the vase's side (the pocket, 50).
TopoDS_Shape rib(const TopoDS_Shape& body) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-15.0, -115.0, 40.0), 30.0, 115.0, 70.0).Shape();
  const TopoDS_Shape outer =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), 110.0, 150.0).Shape();
  return BRepAlgoAPI_Cut(BRepAlgoAPI_Common(box, outer).Shape(), body).Shape();
}

TopoDS_Shape pocket(const TopoDS_Shape& body) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-15.0, -115.0, 40.0), 30.0, 115.0, 70.0).Shape();
  const TopoDS_Shape inner =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), 50.0, 150.0).Shape();
  return BRepAlgoAPI_Cut(BRepAlgoAPI_Common(box, body).Shape(), inner).Shape();
}

// The shape turned by `degrees` about Z; `copied` copies its geometry,
// otherwise the turn is the shape's location.
TopoDS_Shape turned(const TopoDS_Shape& shape, double degrees, bool copied) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), degrees * kPi / 180.0);
  return BRepBuilderAPI_Transform(shape, turn, copied).Shape();
}

double volume_of(const TopoDS_Shape& shape) { return g::mass_properties(g::Shape(shape)).volume; }

int solid_count(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The body and the tool combined by `op`: one valid solid of `expected`
// volume (relative 1e-6), or a failed check.
void combined(g::BooleanOp op, const TopoDS_Shape& body, const TopoDS_Shape& tool, double expected,
              const char* what) {
  const g::Shape target(body);
  const g::Shape cutter(tool);
  g::BooleanResult result;
  try {
    result = g::boolean(op, {&target}, cutter);
  } catch (const std::exception& error) {
    std::printf("  %s failed: %s\n", what, error.what());
    CHECK(false);
    return;
  }
  CHECK(result.touched == std::vector<bool>{true});
  CHECK(result.pieces.size() == 1);
  if (result.pieces.size() != 1) {
    return;
  }
  const TopoDS_Shape& shape = result.pieces.front().shape->occt();
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  CHECK(solid_count(shape) == 1);
  const double volume = volume_of(shape);
  std::printf("  %s: %.6f mm3, expected %.6f\n", what, volume, expected);
  CHECK(std::abs(volume - expected) < 1e-6 * expected);
}

// The rib joined a quarter turn from the seam, and turned onto it (its
// middle on the seam, and 10 degrees past it), its turn a location or its
// geometry copied.
void test_rib_joined_across_the_seam() {
  const TopoDS_Shape body = vase();
  const TopoDS_Shape one = rib(body);
  const double expected = volume_of(body) + volume_of(one);
  CHECK(volume_of(one) > 1000.0);
  combined(g::BooleanOp::Join, body, one, expected, "the rib a quarter turn from the seam");
  for (const bool copied : {false, true}) {
    combined(g::BooleanOp::Join, body, turned(one, 90.0, copied), expected,
             copied ? "the rib copied onto the seam" : "the rib turned onto the seam");
    combined(g::BooleanOp::Join, body, turned(one, 80.0, copied), expected,
             copied ? "the rib copied across the seam" : "the rib turned across the seam");
  }
}

// The four ribs a quarter turn apart joined at once, one of them on the
// seam: the copies of a pattern built once.
void test_four_ribs_joined_at_once() {
  const TopoDS_Shape body = vase();
  const TopoDS_Shape one = rib(body);
  BRep_Builder builder;
  TopoDS_Compound ribs;
  builder.MakeCompound(ribs);
  for (int k = 0; k < 4; ++k) {
    builder.Add(ribs, k == 0 ? one : turned(one, 90.0 * k, false));
  }
  combined(g::BooleanOp::Join, body, ribs, volume_of(body) + 4.0 * volume_of(one), "four ribs at once");
}

// The pocket cut a quarter turn from the seam and across it.
void test_pocket_cut_across_the_seam() {
  const TopoDS_Shape body = vase();
  const TopoDS_Shape one = pocket(body);
  const double expected = volume_of(body) - volume_of(one);
  CHECK(volume_of(one) > 1000.0);
  combined(g::BooleanOp::Cut, body, one, expected, "the pocket a quarter turn from the seam");
  combined(g::BooleanOp::Cut, body, turned(one, 90.0, false), expected, "the pocket on the seam");
  combined(g::BooleanOp::Cut, body, turned(one, 80.0, true), expected, "the pocket across the seam");
}

} // namespace

MITCAD_BUNDLED_TEST(moved_seams) {
  test::guarded("test_rib_joined_across_the_seam", test_rib_joined_across_the_seam);
  test::guarded("test_four_ribs_joined_at_once", test_four_ribs_joined_at_once);
  test::guarded("test_pocket_cut_across_the_seam", test_pocket_cut_across_the_seam);
  if (test::failures == 0) {
    std::puts("test_moved_seams: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
