// SPDX-License-Identifier: MIT
// The floor edges of a slot rounded where a pocket across the slot's start
// leaves the slot's walls only 5 high over a short stretch (GitHub
// mitcad/Mitcad#799, mitcad#2697).
//
// A block (x -20..20, y 0..30, z 0..30); a pocket across it (y 2..6, down
// to z 20); a slot 15 wide (x -7.5..7.5) from y 5 out through the block's
// end at y 30, down to z 15. The slot's walls stand 5 high (z 15..20) over
// y 5..6, where the pocket crosses the slot, and 15 high along the rest.
// A floor edge rounded with a radius above 5 reaches past the walls' top
// over that stretch: the rounding is cut there by the pocket's floor
// (z 20) and its far wall (y 6) grown out to meet it, and is tangent to the
// wall along the rest. Before, the space past the low stretch that the
// rounding was cut by ran on along the whole slot above z 20, and the
// rounding came out cut off flat at z 20 all along the wall: a step out of
// the wall (0.305 wide at 7, 0.084 at 6).
//
// Cases: the right edge at 5, 6 and 7, the left at 7, both at 7 as one
// fillet and as two. Each: one valid closed solid holding the whole input,
// no face on the pocket floor's plane past the pocket (the step's top), and
// sections worked out from the shapes: across the slot at y 18 (the full
// quarter round), through the walls at z 17.5 (the rounding along the
// whole slot, the low stretch too) and at z 21 (the rounding above the
// pocket's floor only past the pocket: a step takes it away there, a lip
// left standing in the pocket adds to it).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/analysis/section.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The block.
constexpr double kHalfWidth = 20.0;
constexpr double kLength = 30.0;
constexpr double kHeight = 30.0;
// The pocket across it: y kPocketStart..kPocketEnd, down to kPocketFloor.
constexpr double kPocketStart = 2.0;
constexpr double kPocketEnd = 6.0;
constexpr double kPocketFloor = 20.0;
// The slot: x -kSlot..kSlot, from y kSlotStart, down to kSlotFloor.
constexpr double kSlot = 7.5;
constexpr double kSlotStart = 5.0;
constexpr double kSlotFloor = 15.0;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

// One solid, every shell of it closed, valid.
bool closed_solid(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
    ++solids;
  }
  if (solids != 1 || !BRepCheck_Analyzer(shape).IsValid()) {
    return false;
  }
  int shells = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SHELL); ex.More(); ex.Next()) {
    ++shells;
    if (!BRep_Tool::IsClosed(ex.Current())) {
      return false;
    }
  }
  return shells > 0;
}

// A rectangle from (x, y), its sides named as a sketch names them, lines
// c<first>..c<first + 3>.
Region named_rectangle(int first, double x, double y, double width, double height) {
  Region r = rectangle_region(x, y, width, height);
  const auto line = [first](int i) { return "c" + std::to_string(first + i); };
  std::string region = "r{";
  for (int i = 0; i < 4; ++i) {
    const std::string name = line(i) + "[" + line((i + 3) % 4) + "," + line((i + 1) % 4) + "]";
    r.loops[0].segments[static_cast<std::size_t>(i)].name = name;
    region += (i == 0 ? "" : ",") + name;
  }
  r.name = region + "}";
  return r;
}

// The rectangle extruded up from z `base` by `height`.
ShapePtr extruded(const std::string& feature, Region region, double base, double height) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(0.0, 0.0, base);
  spec.regions = {std::move(region)};
  spec.start = 0.0;
  spec.end = height;
  return extrude(spec);
}

ShapePtr cut(const ShapePtr& body, const ShapePtr& tool) {
  return boolean(BooleanOp::Cut, {body.get()}, *tool).pieces.at(0).shape;
}

// The block with the pocket and the slot cut.
ShapePtr slotted_block() {
  const ShapePtr block = extruded("F1", named_rectangle(1, -kHalfWidth, 0.0, 2.0 * kHalfWidth, kLength), 0.0, kHeight);
  const ShapePtr pocket = extruded(
      "F2", named_rectangle(5, -kHalfWidth - 5.0, kPocketStart, 2.0 * kHalfWidth + 10.0, kPocketEnd - kPocketStart),
      kPocketFloor, kHeight - kPocketFloor + 5.0);
  const ShapePtr slot = extruded("F3", named_rectangle(9, -kSlot, kSlotStart, 2.0 * kSlot, kLength + 5.0 - kSlotStart),
                                 kSlotFloor, kHeight - kSlotFloor + 5.0);
  return cut(cut(block, pocket), slot);
}

// The name of the straight edge whose middle is `middle`; empty where none.
std::string edge_at(const Shape& body, const gp_Pnt& middle) {
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body.edge(e));
    if (curve.GetType() != GeomAbs_Line) {
      continue;
    }
    if (curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(middle) < 1e-7) {
      return body.edge_name(e);
    }
  }
  return {};
}

// The floor edges along the slot: on the right (x 7.5) and on the left.
const gp_Pnt kRightMiddle(kSlot, 0.5 * (kSlotStart + kLength), kSlotFloor);
const gp_Pnt kLeftMiddle(-kSlot, 0.5 * (kSlotStart + kLength), kSlotFloor);

// The area of the body's section by the plane through `origin` with
// `normal`.
double section_area(const Shape& body, const mitcad::analysis::Vec3& origin, const mitcad::analysis::Vec3& normal) {
  mitcad::analysis::Plane plane;
  plane.origin = origin;
  plane.normal = normal;
  return mitcad::analysis::section(body.occt(), plane).area;
}

// How far into the slot from its wall a rounding of `radius` reaches at
// height z (0 above its contact on the wall, at kSlotFloor + radius).
double width_at(double radius, double z) {
  const double below = kSlotFloor + radius - z;
  if (!(below > 0.0)) {
    return 0.0;
  }
  if (below >= radius) {
    return radius;
  }
  return radius - std::sqrt(radius * radius - below * below);
}

// The faces on the pocket floor's plane (z 20) reaching past the pocket
// (y beyond kPocketEnd): the top of a step left along the wall.
int step_faces(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face& face = TopoDS::Face(ex.Current());
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (!plane.Axis().Direction().IsParallel(gp::DZ(), 1e-9) ||
        std::abs(plane.Location().Z() - kPocketFloor) > 1e-6) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::AddOptimal(face, box, false, false);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (y1 > kPocketEnd + 1e-4) {
      ++count;
    }
  }
  return count;
}

// The checks of a slot rounded with `radius` on `edges` (1 or 2 of them).
void check_rounded(const char* label, const Shape& body, const ShapePtr& result, double radius, int edges) {
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& shape = result->occt();
  for (const std::string& note : result->notes()) {
    std::printf("%s: note: %s\n", label, note.c_str());
  }
  CHECK(closed_solid(shape));
  // (A rounding of concave edges only adds: the whole input within it.)
  const double before = volume_of(body.occt());
  BRepAlgoAPI_Cut left(body.occt(), shape);
  CHECK(left.IsDone());
  if (left.IsDone()) {
    CHECK(volume_of(left.Shape()) < 1e-6 * before);
  }
  const int steps = step_faces(shape);
  if (steps != 0) {
    std::fprintf(stderr, "%s: %d face(s) on the pocket floor's plane along the slot: a step\n", label, steps);
  }
  CHECK(steps == 0);
  const double n = static_cast<double>(edges);
  const double corner = radius * radius * (1.0 - kPi / 4.0);
  const double wide = 2.0 * kHalfWidth;
  // Across the slot past the pocket: the block less the slot, each edge's
  // quarter round.
  const double across = section_area(*result, {0.0, 18.0, 0.0}, {0.0, 1.0, 0.0});
  const double across_expected = wide * kHeight - 2.0 * kSlot * (kHeight - kSlotFloor) + n * corner;
  // Below the pocket's floor: the block less the slot from its start, each
  // rounding along the whole slot.
  const double low = section_area(*result, {0.0, 0.0, 17.5}, {0.0, 0.0, 1.0});
  const double low_expected =
      wide * kLength - 2.0 * kSlot * (kLength - kSlotStart) + n * width_at(radius, 17.5) * (kLength - kSlotStart);
  // Above it: the block less the pocket and the slot past it, each rounding
  // past the pocket only.
  const double high = section_area(*result, {0.0, 0.0, 21.0}, {0.0, 0.0, 1.0});
  const double high_expected = wide * kLength - wide * (kPocketEnd - kPocketStart) -
                               2.0 * kSlot * (kLength - kPocketEnd) +
                               n * width_at(radius, 21.0) * (kLength - kPocketEnd);
  std::printf("%s: sections at y 18 %.6f (%.6f), z 17.5 %.6f (%.6f), z 21 %.6f (%.6f)\n", label, across,
              across_expected, low, low_expected, high, high_expected);
  CHECK_NEAR_TOL(across, across_expected, 1e-7);
  CHECK_NEAR_TOL(low, low_expected, 1e-7);
  CHECK_NEAR_TOL(high, high_expected, 1e-7);
}

// The edges at `middles` rounded with `radius` as one fillet, checked.
void round_and_check(const char* label, double radius, const std::vector<gp_Pnt>& middles) {
  const ShapePtr body = slotted_block();
  CHECK(closed_solid(body->occt()));
  FilletSet set;
  set.radius = radius;
  for (const gp_Pnt& middle : middles) {
    const std::string edge = edge_at(*body, middle);
    CHECK(!edge.empty());
    if (edge.empty()) {
      return;
    }
    set.edges.push_back(edge);
  }
  ShapePtr result;
  try {
    result = fillet("F4", *body, {set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the fillet failed: %s\n", label, error.what());
    CHECK(false);
    return;
  }
  check_rounded(label, *body, result, radius, static_cast<int>(middles.size()));
}

void test_right_edge_at_the_walls_low_height() { round_and_check("right 5", 5.0, {kRightMiddle}); }

void test_right_edge_past_the_low_walls() { round_and_check("right 6", 6.0, {kRightMiddle}); }

void test_right_edge_at_seven() { round_and_check("right 7", 7.0, {kRightMiddle}); }

void test_left_edge_at_seven() { round_and_check("left 7", 7.0, {kLeftMiddle}); }

void test_both_edges_as_one_fillet() { round_and_check("both 7", 7.0, {kRightMiddle, kLeftMiddle}); }

// The right edge, then the left on its result, each a fillet of its own.
void test_both_edges_as_two_fillets() {
  const ShapePtr body = slotted_block();
  ShapePtr result = body;
  int feature = 4;
  for (const gp_Pnt& middle : {kRightMiddle, kLeftMiddle}) {
    const std::string edge = edge_at(*result, middle);
    CHECK(!edge.empty());
    if (edge.empty()) {
      return;
    }
    FilletSet set;
    set.radius = 7.0;
    set.edges = {edge};
    try {
      result = fillet("F" + std::to_string(feature++), *result, {set});
    } catch (const std::exception& error) {
      std::fprintf(stderr, "two fillets: the fillet failed: %s\n", error.what());
      CHECK(false);
      return;
    }
    CHECK(result != nullptr);
    if (!result) {
      return;
    }
  }
  check_rounded("two fillets", *body, result, 7.0, 2);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_slot_wall_low_stretch) {
  test::guarded("test_right_edge_at_the_walls_low_height", test::test_right_edge_at_the_walls_low_height);
  test::guarded("test_right_edge_past_the_low_walls", test::test_right_edge_past_the_low_walls);
  test::guarded("test_right_edge_at_seven", test::test_right_edge_at_seven);
  test::guarded("test_left_edge_at_seven", test::test_left_edge_at_seven);
  test::guarded("test_both_edges_as_one_fillet", test::test_both_edges_as_one_fillet);
  test::guarded("test_both_edges_as_two_fillets", test::test_both_edges_as_two_fillets);
  if (test::failures == 0) {
    std::puts("test_fillet_slot_wall_low_stretch: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
