// SPDX-License-Identifier: MIT
// Work a rounding on a large body left out where it does not change the
// result (mitcad#5617):
// - the groups of edges of one kind are tried one of each kind alone first
//   only where that costs less than half of the build of all of them
//   together, a try costing work on the whole body as well as the kernel's
//   rounding of its edges (detail::alone_first_pays): on a body of 800
//   faces with four corner edges apart, a group alone costs about as much
//   as all four, and they are not tried alone; on a plate with ribs (the
//   case of mitcad#3375) they still are;
// - at the end of a concave edge whose corner just past the end holds only
//   the body's material, no air touches the end's plane, told by the faces
//   near the corner and one point (detail::corner_past_end_filled) without
//   the corner's boolean through the body. The body: a block 40 x 40 x 20
//   with a pocket 20 x 20 x 10 from its top; at the lower end of the
//   pocket's upright corner at x = y = 10 the corner past the end lies
//   under the floor, in the material; with a hole under the floor at the
//   corner a face reaches into it and the question stays open; at the
//   upper end the corner past it is air.

#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/corner_past_end.hpp"
#include "../src/dressup_groups.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The corner's legs and how far past the end the corner is looked at, as
// filled_on_past_ends takes them for a rounding of 2 (its contact a bit
// over 2, a twentieth of it behind the faces).
constexpr double kTouch = 2.0;
constexpr double kDepth = 0.1;
constexpr double kNear = 1.0e-5;

TopoDS_Shape box(double x0, double y0, double z0, double x1, double y1, double z1) {
  return BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Shape();
}

// The block with the pocket from its top.
TopoDS_Shape pocketed() { return BRepAlgoAPI_Cut(box(0, 0, 0, 40, 40, 20), box(10, 10, 10, 30, 30, 21)).Shape(); }

// The same with a hole of radius 1 under the floor at the corner x = y = 10.
TopoDS_Shape pocketed_with_hole() {
  const TopoDS_Shape hole =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(11.5, 11.5, -1), gp_Dir(0, 0, 1)), 1.0, 11.5).Shape();
  return BRepAlgoAPI_Cut(pocketed(), hole).Shape();
}

void test_groups_alone_weighed_on_the_body() {
  // The reported case: four corner edges apart, one each, of one kind, on
  // a body of 800 faces: the try of one alone costs about as much as all
  // four, not tried alone.
  CHECK(!detail::alone_first_pays(800, {1}, 4));
  // So also with a few edges in each group.
  CHECK(!detail::alone_first_pays(800, {3}, 12));
  // The same four corners on the pocketed block of 11 faces: tried alone.
  CHECK(detail::alone_first_pays(11, {1}, 4));
  // The plate of mitcad#3375 (test_fillet_alike_groups): eight ribs, both
  // top edges of each, two kinds, about 52 faces: tried alone.
  CHECK(detail::alone_first_pays(52, {2, 2}, 16));
  // Without the body's work the rule of the edges alone: one group of each
  // kind costs less than half of all of them.
  CHECK(detail::alone_first_pays(0, {2}, 6));
  CHECK(!detail::alone_first_pays(0, {2}, 4));
  CHECK(!detail::alone_first_pays(0, {2, 2}, 8));
}

void test_corner_under_the_floor_is_material() {
  const TopoDS_Shape body = pocketed();
  BRepClass3d_SolidClassifier classifier(body);
  // The lower end of the corner at x = y = 10, on the floor at z = 10: the
  // corner (x > 10, y > 10) under the floor.
  const gp_Pnt lower(10, 10, 10);
  CHECK(detail::corner_past_end_filled(body, classifier, lower, gp_Vec(kTouch, 0, 0), gp_Vec(0, kTouch, 0),
                                       gp_Dir(0, 0, -1), kDepth, kNear));
  // The legs given the other way round: the same.
  CHECK(detail::corner_past_end_filled(body, classifier, lower, gp_Vec(0, kTouch, 0), gp_Vec(kTouch, 0, 0),
                                       gp_Dir(0, 0, -1), kDepth, kNear));
  // Deeper, still only material (the block's bottom at z = 0).
  CHECK(detail::corner_past_end_filled(body, classifier, lower, gp_Vec(kTouch, 0, 0), gp_Vec(0, kTouch, 0),
                                       gp_Dir(0, 0, -1), 5.0, kNear));
  // Down through the bottom: the bottom face reaches into it, open.
  CHECK(!detail::corner_past_end_filled(body, classifier, lower, gp_Vec(kTouch, 0, 0), gp_Vec(0, kTouch, 0),
                                        gp_Dir(0, 0, -1), 12.0, kNear));
  // The upper end, on the block's top at z = 20: air past it.
  const gp_Pnt upper(10, 10, 20);
  CHECK(!detail::corner_past_end_filled(body, classifier, upper, gp_Vec(kTouch, 0, 0), gp_Vec(0, kTouch, 0),
                                        gp_Dir(0, 0, 1), kDepth, kNear));
  // Not deeper than the distance allowed: open.
  CHECK(!detail::corner_past_end_filled(body, classifier, lower, gp_Vec(kTouch, 0, 0), gp_Vec(0, kTouch, 0),
                                        gp_Dir(0, 0, -1), kNear, kNear));
}

void test_hole_under_the_corner_leaves_it_open() {
  const TopoDS_Shape body = pocketed_with_hole();
  BRepClass3d_SolidClassifier classifier(body);
  CHECK(!detail::corner_past_end_filled(body, classifier, gp_Pnt(10, 10, 10), gp_Vec(kTouch, 0, 0),
                                        gp_Vec(0, kTouch, 0), gp_Dir(0, 0, -1), kDepth, kNear));
  // The corner at x = 30, y = 10 has no hole under it.
  CHECK(detail::corner_past_end_filled(body, classifier, gp_Pnt(30, 10, 10), gp_Vec(-kTouch, 0, 0),
                                       gp_Vec(0, kTouch, 0), gp_Dir(0, 0, -1), kDepth, kNear));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_large_body_tries) {
  test::guarded("test_groups_alone_weighed_on_the_body", test::test_groups_alone_weighed_on_the_body);
  test::guarded("test_corner_under_the_floor_is_material", test::test_corner_under_the_floor_is_material);
  test::guarded("test_hole_under_the_corner_leaves_it_open", test::test_hole_under_the_corner_leaves_it_open);
  if (test::failures == 0) {
    std::puts("test_fillet_large_body_tries: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
