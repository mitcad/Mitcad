// SPDX-License-Identifier: MIT
// A cutter turned into place cuts a block with a hole, and the overlap proof
// sees a small common volume of large faces (mitcad#4589, a report from
// 0.87.0: a solid copied at an earlier point of the timeline, pasted and
// turned with Move/Copy's Rotate into the side of a block whose top has a
// screw hole, for a nut's recess; Combine › Cut left the block whole).
//
// The reported design is not available; these are its shapes as the
// report's picture shows them, built here alone:
//   - The block 30 x 20 x 20 (x, y, z from 0) with a screw hole of
//     diameter 3.2 through it along z at (26, 10).
//   - The cutter where it was made: a box 2.5 x 5.5 x 12 at x in [40, 42.5],
//     y in [0, 5.5], z in [0, 12]. Moved as a Move moves a body (move_shape:
//     a location on the same B-rep), first turned a quarter about the y axis
//     through the origin (the rotation's cosines a few 1e-17 off zero, as a
//     Rotate's are), then shifted by (22, 7.25, 53.5): x in [22, 34], y in
//     [7.25, 12.75], z in [11, 13.5]: 8 mm into the block through its face
//     x = 30, 4 mm out of it, across the hole.
// The cut removes the cutter's part inside the block less the hole's part
// there: 8 x 5.5 x 2.5 - pi 1.6^2 2.5. A box built where the turned cutter
// is (the control) removes the same; the intersection keeps that volume.
// The cutter moved to x = 30 (its face on the block's face) and to x = 30.5
// (a gap) touches nothing: the block stays as it was, untouched.
//
// The overlap proof (detail::shapes_overlap, boolean.cpp's overlaps, which
// tells a cut the kernel missed from one that removes no material): before
// mitcad#4589 its 5 x 5 grid of points over each whole face stepped past a
// cutter 2 x 2 mm crossing a slab 1000 x 1000 x 2 mm at 600 mm along its
// length (no point of either's faces inside the other), so a cut the kernel
// left whole there would have been taken for one that removes nothing. It
// now takes its points where the other shape's box is; touching and apart
// stay unproven.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <memory>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Bnd_Box.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/contact.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/transform.hpp"

namespace {

namespace g = mitcad::geometry;

constexpr double kHoleRadius = 1.6;

TopoDS_Shape box(double x0, double y0, double z0, double x1, double y1, double z1) {
  return BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Shape();
}

// The block with its screw hole (the hole cut longer than the block).
g::Shape block() {
  const TopoDS_Shape solid = box(0.0, 0.0, 0.0, 30.0, 20.0, 20.0);
  const TopoDS_Shape hole =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(26.0, 10.0, -5.0), gp_Dir(0.0, 0.0, 1.0)), kHoleRadius, 30.0).Shape();
  BRepAlgoAPI_Cut cut(solid, hole);
  CHECK(cut.IsDone());
  return g::Shape(cut.Shape());
}

double block_volume() { return 30.0 * 20.0 * 20.0 - test::kPi * kHoleRadius * kHoleRadius * 20.0; }

// What the turned cutter has in common with the block.
double common_volume() { return 8.0 * 5.5 * 2.5 - test::kPi * kHoleRadius * kHoleRadius * 2.5; }

// The cutter made at the earlier place, turned a quarter about y through the
// origin, then shifted along x by `x` (22 into the block), as two Moves
// move it.
g::ShapePtr turned_cutter(double x) {
  const g::Shape made(box(40.0, 0.0, 0.0, 42.5, 5.5, 12.0));
  const double c = std::cos(test::kPi / 2.0);
  const double s = std::sin(test::kPi / 2.0);
  g::Affine turn;
  turn.linear = {{{c, 0.0, s}, {0.0, 1.0, 0.0}, {-s, 0.0, c}}};
  const g::ShapePtr turned = g::move_shape(made, turn);
  g::Affine shift;
  shift.translation = {x, 7.25, 53.5};
  return g::move_shape(*turned, shift);
}

void check_box(const g::Shape& shape, double x0, double y0, double z0, double x1, double y1, double z1) {
  Bnd_Box bounds;
  BRepBndLib::Add(shape.occt(), bounds, false);
  double a[6] = {0, 0, 0, 0, 0, 0};
  bounds.Get(a[0], a[1], a[2], a[3], a[4], a[5]);
  const double want[6] = {x0, y0, z0, x1, y1, z1};
  for (int k = 0; k < 6; ++k) {
    CHECK(std::abs(a[k] - want[k]) < 1.0e-5);
  }
}

// The volume of a cut's or an intersection's one piece of the target.
double piece_volume(const g::BooleanResult& result) {
  CHECK(result.touched.size() == 1);
  CHECK(result.pieces.size() == 1);
  return result.pieces.empty() ? 0.0 : g::volume(*result.pieces.front().shape);
}

void test_a_turned_cutter_cuts_the_block_where_it_is() {
  const g::Shape target = block();
  CHECK_NEAR(g::volume(target), block_volume());
  const g::ShapePtr cutter = turned_cutter(22.0);
  check_box(*cutter, 22.0, 7.25, 11.0, 34.0, 12.75, 13.5);
  CHECK(g::detail::shapes_overlap(target, *cutter));

  const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {&target}, *cutter);
  CHECK(!cut.touched.empty() && cut.touched[0]);
  const double removed = block_volume() - piece_volume(cut);
  std::printf("  turned cutter: removed %.6f of %.6f in common\n", removed, common_volume());
  CHECK_NEAR_TOL(removed, common_volume(), 1.0e-5);

  // The control: a box built where the turned cutter is.
  const g::Shape control(box(22.0, 7.25, 11.0, 34.0, 12.75, 13.5));
  const g::BooleanResult same = g::boolean(g::BooleanOp::Cut, {&target}, control);
  CHECK(!same.touched.empty() && same.touched[0]);
  CHECK_NEAR_TOL(block_volume() - piece_volume(same), common_volume(), 1.0e-5);

  // Intersect, which shares the overlap's retry, keeps the common volume.
  const g::BooleanResult common = g::boolean(g::BooleanOp::Intersect, {&target}, *cutter);
  CHECK(!common.touched.empty() && common.touched[0]);
  CHECK_NEAR_TOL(piece_volume(common), common_volume(), 1.0e-5);

  // Neither operand changed.
  CHECK_NEAR(g::volume(target), block_volume());
  CHECK_NEAR(g::volume(*cutter), 2.5 * 5.5 * 12.0);
}

void test_a_turned_cutter_on_the_face_or_apart_removes_nothing() {
  const g::Shape target = block();
  for (const double x : {30.0, 30.5}) {
    const g::ShapePtr cutter = turned_cutter(x);
    check_box(*cutter, x, 7.25, 11.0, x + 12.0, 12.75, 13.5);
    CHECK(!g::detail::shapes_overlap(target, *cutter));
    const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {&target}, *cutter);
    std::printf("  cutter at x = %.1f: touched %d, %zu pieces\n", x,
                cut.touched.empty() ? -1 : static_cast<int>(cut.touched[0]), cut.pieces.size());
    CHECK(cut.touched.size() == 1 && !cut.touched[0]);
    CHECK(cut.pieces.empty());
  }
  CHECK_NEAR(g::volume(target), block_volume());
}

void test_a_small_crossing_of_large_faces_is_proven() {
  const g::Shape slab(box(0.0, 0.0, 600.0, 1000.0, 1000.0, 602.0));
  const g::Shape crossing(box(1.0, 1.0, 0.0, 3.0, 3.0, 1000.0));
  CHECK(g::detail::shapes_overlap(slab, crossing));
  CHECK(g::detail::shapes_overlap(crossing, slab));
  // The kernel's own cut of them is right: 8 mm3 removed.
  const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {&slab}, crossing);
  CHECK(!cut.touched.empty() && cut.touched[0]);
  CHECK_NEAR_TOL(2.0e6 - piece_volume(cut), 8.0, 1.0e-4);
  // On the slab's top face, and 0.5 mm above it: not proven.
  const g::Shape on_top(box(1.0, 1.0, 602.0, 3.0, 3.0, 1000.0));
  CHECK(!g::detail::shapes_overlap(slab, on_top));
  const g::Shape above(box(1.0, 1.0, 602.5, 3.0, 3.0, 1000.0));
  CHECK(!g::detail::shapes_overlap(slab, above));
}

// (mitcad#4660) The same small crossing away from the slab's corner (a post
// 2 x 2 through it at (437, 612), as cli.combine_small_overlap's Combine
// Intersect, scoped Combine Cut and Extrude Cut make it): proven both ways;
// the cut removes the 8 mm3 and the intersection keeps them, neither operand
// changed. On the slab's top face and 0.5 mm above it: not proven, the cut
// leaves the slab untouched and the intersection keeps nothing, neither
// refused as an overlap the kernel missed.
void test_a_small_crossing_intersects_and_cuts_and_a_touch_does_not() {
  const g::Shape slab(box(0.0, 0.0, 600.0, 1000.0, 1000.0, 602.0));
  const g::Shape post(box(437.0, 612.0, 0.0, 439.0, 614.0, 1000.0));
  CHECK(g::detail::shapes_overlap(slab, post));
  CHECK(g::detail::shapes_overlap(post, slab));
  const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {&slab}, post);
  CHECK(!cut.touched.empty() && cut.touched[0]);
  CHECK_NEAR_TOL(2.0e6 - piece_volume(cut), 8.0, 1.0e-4);
  const g::BooleanResult common = g::boolean(g::BooleanOp::Intersect, {&slab}, post);
  CHECK(!common.touched.empty() && common.touched[0]);
  CHECK_NEAR_TOL(piece_volume(common), 8.0, 1.0e-6);
  if (common.pieces.size() == 1) {
    check_box(*common.pieces.front().shape, 437.0, 612.0, 600.0, 439.0, 614.0, 602.0);
  }
  CHECK_NEAR_TOL(g::volume(slab), 2.0e6, 1.0e-4);
  CHECK_NEAR_TOL(g::volume(post), 4000.0, 1.0e-6);

  for (const double z : {602.0, 602.5}) {
    const g::Shape touching(box(437.0, 612.0, z, 439.0, 614.0, 1000.0));
    CHECK(!g::detail::shapes_overlap(slab, touching));
    CHECK(!g::detail::shapes_overlap(touching, slab));
    const g::BooleanResult none = g::boolean(g::BooleanOp::Cut, {&slab}, touching);
    std::printf("  post from z = %.1f: cut touched %d, %zu pieces\n", z,
                none.touched.empty() ? -1 : static_cast<int>(none.touched[0]), none.pieces.size());
    CHECK(none.touched.size() == 1 && !none.touched[0]);
    CHECK(none.pieces.empty());
    const g::BooleanResult apart = g::boolean(g::BooleanOp::Intersect, {&slab}, touching);
    std::printf("  post from z = %.1f: intersection touched %d, %zu pieces\n", z,
                apart.touched.empty() ? -1 : static_cast<int>(apart.touched[0]), apart.pieces.size());
    CHECK(apart.touched.size() == 1 && !apart.touched[0]);
    CHECK(apart.pieces.empty());
  }
  CHECK_NEAR_TOL(g::volume(slab), 2.0e6, 1.0e-4);
}

} // namespace

MITCAD_BUNDLED_TEST(combine_turned_cutter) {
  test::guarded("test_a_turned_cutter_cuts_the_block_where_it_is", test_a_turned_cutter_cuts_the_block_where_it_is);
  test::guarded("test_a_turned_cutter_on_the_face_or_apart_removes_nothing",
                test_a_turned_cutter_on_the_face_or_apart_removes_nothing);
  test::guarded("test_a_small_crossing_of_large_faces_is_proven", test_a_small_crossing_of_large_faces_is_proven);
  test::guarded("test_a_small_crossing_intersects_and_cuts_and_a_touch_does_not",
                test_a_small_crossing_intersects_and_cuts_and_a_touch_does_not);
  if (test::failures == 0) {
    std::puts("test_combine_turned_cutter: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
