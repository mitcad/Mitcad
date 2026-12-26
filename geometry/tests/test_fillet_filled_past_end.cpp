// SPDX-License-Identifier: MIT
// A concave rounding whose fill runs on past its edge's end through a slot
// in a thin end wall (mitcad#5061).
//
// A channel 19 wide (y 1..20) on a floor at z = 0, between an outer wall
// (y > 20) and a rib 1 thick (y 0..1, x 1..26), open above. The channel
// ends at x = 25 at a wall 1 thick (x 25..26) with a slot through it
// (y 7..14) that reaches the floor; beyond is a gap 1 wide (x 26..27,
// y -6..18) up to a block (x > 27). The gap's outer side is at y = 18, so
// the outer wall's material goes on behind the plane y = 20 past the end;
// behind the rib's plane y = 1 the gap is air. At the channel's start
// (x = 2) a wall 1 thick has the same slot, but stopping 0.8 above the
// floor.
//
// The floor's edges with the outer wall and with the rib are rounded with
// 9: the balls' centres run at y = 11 and y = 10, z = 9, in front of the
// slots. The geometry kernel ends both roundings against the end wall.
// - The outer rounding's fill is run on straight along its edge through
//   the slot, over the end wall's top and across the gap up to the block,
//   and merged with the body (filled_on_past_ends): the floor goes on
//   through the slot past the end, and the material lies behind both of the
//   edge's planes along the run. The reference is the body joined with the
//   rounding's fill made apart, a prism from the start wall into the block.
// - The rib-side rounding keeps the kernel's end: the rib ends at the end
//   wall's back, so the material behind its plane does not go on along the
//   run (the design this comes from turns that rounding's section round
//   the rib's end, which is not built).
// - At the start neither is run on: the slot stops short of the floor.
//
// The ends are looked at on the body's part near them, a stretch past the end
// first (mitcad#6440). Two larger channels, the outer rounding's volume exact
// on both:
// - its base goes on 400 beyond the start with 38 ribs across it, so that a
//   part of the body is cut out round the ends, and each end's own of that;
// - its gap is 60 wide, longer than the stretch, so that the run is measured
//   over the whole body.
// The ctest runs with MITCAD_DRESSUP_TRIES and fails where a rounding looks
// at more than one end over the whole run.

#include <cmath>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 9.0;
// The outer wall's and the rib's faces towards the channel.
constexpr double kOuter = 20.0;
constexpr double kRib = 1.0;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return props.Mass();
}

TopoDS_Shape box(double x0, double y0, double z0, double x1, double y1, double z1) {
  return BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Shape();
}

// The body: the floor's base, the outer wall, the rib, the two end walls
// with their slots, the gaps' outer sides and the blocks beyond, joined and
// the faces of one plane merged. The far gap is `gap` wide; with
// `ribbed_base` the base goes on beyond the start block, ribs across it.
TopoDS_Shape channel_body(double gap = 1.0, bool ribbed_base = false) {
  const double block = 26.0 + gap;
  std::vector<TopoDS_Shape> parts = {
      box(-3, -6, -6, block + 13, 30, 0),     // the base under the floor
      box(-3, 20, 0, block + 13, 30, 14),     // the outer wall
      box(1, 0, 0, 26, 1, 14),      // the rib
      box(25, 1, 0, 26, 7, 14),     // the end wall beside its slot
      box(25, 14, 0, 26, 20, 14),   //
      box(26, 18, 0, block, 20, 14),          // the far gap's outer side
      box(block, -6, 0, block + 13, 20, 14),   // the block beyond the far gap
      box(1, 1, 0, 2, 7, 14),       // the start wall beside its slot
      box(1, 14, 0, 2, 20, 14),     //
      box(1, 7, 0, 2, 14, 0.8),     // the start slot's bottom, over the floor
      box(-3, -6, 0, 0, 20, 14),    // the block beyond the start gap
  };
  if (ribbed_base) {
    parts.push_back(box(-403, -6, -6, -3, 30, 0));
    for (int i = 0; i < 38; ++i) {
      const double x = -20.0 - 10.0 * i;
      parts.push_back(box(x, -6, 0, x + 4, 30, 10));
    }
  }
  TopoDS_Shape joined = parts.front();
  for (std::size_t i = 1; i < parts.size(); ++i) {
    joined = BRepAlgoAPI_Fuse(joined, parts[i]).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(joined, true, true, false);
  unify.Build();
  return unify.Shape();
}

// The floor's edge with the face at y = `wall`, between the two end walls.
std::string floor_edge(const Shape& shape, double wall) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (BRep_Tool::Degenerated(shape.edge(i))) {
      continue;
    }
    const BRepAdaptor_Curve curve(shape.edge(i));
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    if (std::abs(a.Y() - wall) <= 1e-6 && std::abs(b.Y() - wall) <= 1e-6 && std::abs(a.Z()) <= 1e-6 &&
        std::abs(b.Z()) <= 1e-6 && std::abs(std::min(a.X(), b.X()) - 2.0) <= 1e-6 &&
        std::abs(std::max(a.X(), b.X()) - 25.0) <= 1e-6) {
      return shape.edge_name(i);
    }
  }
  return {};
}

// The outer rounding's fill made apart: the corner between the floor and
// the outer wall less the ball's cylinder, from the start wall into the
// block beyond the far gap, `gap` wide.
TopoDS_Shape outer_fill(double gap = 1.0) {
  const TopoDS_Shape corner = box(2, kOuter - kRadius, 0, 29 + gap, kOuter, kRadius);
  const TopoDS_Shape ball =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(1, kOuter - kRadius, kRadius), gp_Dir(1, 0, 0)), kRadius, 29 + gap)
          .Shape();
  return BRepAlgoAPI_Cut(corner, ball).Shape();
}

bool inside(const Shape& shape, const gp_Pnt& point) {
  return BRepClass3d_SolidClassifier(shape.occt(), point, 1e-7).State() == TopAbs_IN;
}

ShapePtr rounded(const Shape& body, const std::vector<std::string>& edges, const char* what) {
  ShapePtr made;
  std::string error;
  try {
    made = fillet("F2", body, edges, kRadius);
  } catch (const std::runtime_error& failed) {
    error = failed.what();
  }
  if (!made) {
    std::fprintf(stderr, "filled past end (%s): %s\n", what, error.c_str());
    return nullptr;
  }
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer ex(made->occt(), TopAbs_SOLID); ex.More(); ex.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  for (int f = 0; f < made->face_count(); ++f) {
    CHECK(!made->face_names(f).empty());
  }
  return made;
}

// Points of the outer rounding's fill run on: in the far slot and in the
// far gap, air before the rounding.
const gp_Pnt kInSlot(25.5, 13.5, 0.1);
const gp_Pnt kInGap(26.5, 16.0, 0.5);
// Points where the rib-side rounding's fill would lie if it were run on
// straight: in the far slot and in the gap behind the rib.
const gp_Pnt kRibSlot(25.5, 8.0, 0.1);
const gp_Pnt kRibGap(26.5, 3.0, 0.2);

void test_outer_rounding_filled_on_through_the_slot() {
  const ShapePtr body = import_body(channel_body(), "F1", 0);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string edge = floor_edge(*body, kOuter);
  CHECK(!edge.empty());
  CHECK(!inside(*body, kInSlot));
  CHECK(!inside(*body, kInGap));
  const ShapePtr made = rounded(*body, {edge}, "outer");
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const double expected = volume_of(BRepAlgoAPI_Fuse(body->occt(), outer_fill()).Shape());
  const double got = volume_of(made->occt());
  std::printf("filled past end: %.9f mm3 added, the reference %.9f\n", got - volume_of(body->occt()),
              expected - volume_of(body->occt()));
  CHECK(std::abs(got - expected) <= 1e-5);
  CHECK(inside(*made, kInSlot));
  CHECK(inside(*made, kInGap));
}

// The outer rounding of a larger channel: its fill run on to the block.
void check_outer_rounding(double gap, bool ribbed_base, const char* what) {
  const ShapePtr body = import_body(channel_body(gap, ribbed_base), "F1", 0);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string edge = floor_edge(*body, kOuter);
  CHECK(!edge.empty());
  const ShapePtr made = rounded(*body, {edge}, what);
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const double before = volume_of(body->occt());
  const double expected = volume_of(BRepAlgoAPI_Fuse(body->occt(), outer_fill(gap)).Shape()) - before;
  const double added = volume_of(made->occt()) - before;
  std::printf("filled past end (%s): %.9f mm3 added, the reference %.9f\n", what, added, expected);
  CHECK(std::abs(added - expected) <= 1e-4);
  CHECK(inside(*made, kInSlot));
  // (In the gap, just before the block.)
  CHECK(inside(*made, gp_Pnt(25.5 + gap, 16.0, 0.5)));
}

void test_ends_beside_a_ribbed_base() { check_outer_rounding(1.0, true, "ribbed base"); }

void test_run_longer_than_the_stretch() { check_outer_rounding(60.0, false, "wide gap"); }

void test_rib_side_rounding_keeps_the_kernels_end() {
  const ShapePtr body = import_body(channel_body(), "F1", 0);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string edge = floor_edge(*body, kRib);
  CHECK(!edge.empty());
  const ShapePtr made = rounded(*body, {edge}, "rib side");
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  // The rounding along the channel; nothing run on past its end.
  CHECK(inside(*made, gp_Pnt(10.0, 2.0, 0.5)));
  CHECK(!inside(*made, kRibSlot));
  CHECK(!inside(*made, kRibGap));
}

void test_both_roundings_together() {
  const ShapePtr body = import_body(channel_body(), "F1", 0);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string outer = floor_edge(*body, kOuter);
  const std::string rib = floor_edge(*body, kRib);
  CHECK(!outer.empty() && !rib.empty());
  const ShapePtr made = rounded(*body, {outer, rib}, "both");
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  CHECK(inside(*made, kInSlot));
  CHECK(inside(*made, kInGap));
  CHECK(!inside(*made, kRibSlot));
  CHECK(!inside(*made, kRibGap));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_filled_past_end) {
  test::guarded("test_outer_rounding_filled_on_through_the_slot", test::test_outer_rounding_filled_on_through_the_slot);
  test::guarded("test_ends_beside_a_ribbed_base", test::test_ends_beside_a_ribbed_base);
  test::guarded("test_run_longer_than_the_stretch", test::test_run_longer_than_the_stretch);
  test::guarded("test_rib_side_rounding_keeps_the_kernels_end", test::test_rib_side_rounding_keeps_the_kernels_end);
  test::guarded("test_both_roundings_together", test::test_both_roundings_together);
  if (test::failures == 0) {
    std::puts("test_fillet_filled_past_end: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
