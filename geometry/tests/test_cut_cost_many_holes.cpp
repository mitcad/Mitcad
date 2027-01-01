// SPDX-License-Identifier: MIT
// One more cut, hole or stud on a plate of many holes measures only what it
// changes (mitcad#8037). Each went along every edge of the plate's top and
// bottom, before and after, to see that the plate had changed, and over all
// of its faces to see that it was not turned inside out: the 550th hole cut
// one by one took five times as long as the 50th. Counted here are the
// boundary curves the integrals go along: as few on a plate with 500 holes as
// on one with 100. The volume the changes add up to, which stands for the
// measured one in that check, is the measured one, also where a cut takes
// holes away and across their edges.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/analysis/common.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/hole.hpp"
#include "mitcad/geometry/query.hpp"

namespace {

namespace g = mitcad::geometry;
namespace analysis = mitcad::analysis;
using g::ShapePtr;

constexpr double kRadius = 2.0;
constexpr double kThick = 5.0;
// The curves one cut or stud may take: its wall's (two rims and the seam both
// ways), the outline it leaves in one or two plane faces, and its cap's.
constexpr std::size_t kFewCurves = 12;

double disc() { return test::kPi * kRadius * kRadius; }

// A 400 x 250 x 5 mm plate with 25 holes in each of `rows` rows, the part
// beyond x = 320 left whole.
ShapePtr plate(int rows) {
  g::Region region = g::rectangle_region(0, 0, 400, 250);
  region.name = "r{plate}";
  int curve = 1;
  for (g::Segment& segment : region.loops.at(0).segments) {
    segment.name = "c" + std::to_string(curve++);
  }
  for (int i = 0; i < 25; ++i) {
    for (int j = 0; j < rows; ++j) {
      g::Region hole = g::circle_region(10.0 + 12.0 * i, 8.0 + 12.0 * j, kRadius);
      hole.loops.at(0).segments.at(0).name = "c" + std::to_string(curve++);
      region.loops.push_back(hole.loops.at(0));
    }
  }
  g::ExtrudeSpec spec;
  spec.feature = "F2";
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = kThick;
  return g::extrude(spec);
}

ShapePtr cylinder(double x, double y, double z, double height) {
  return std::make_shared<g::Shape>(
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, z), gp_Dir(0, 0, 1)), kRadius, height).Shape());
}

ShapePtr block(double x, double y, double z, double dx, double dy, double dz) {
  return std::make_shared<g::Shape>(BRepPrimAPI_MakeBox(gp_Pnt(x, y, z), dx, dy, dz).Shape());
}

// The one piece the operation leaves of the body; null when it is another.
ShapePtr one_piece(g::BooleanOp op, const ShapePtr& body, const ShapePtr& tool) {
  const g::BooleanResult result = g::boolean(op, {body.get()}, *tool);
  CHECK(result.touched == std::vector<bool>{true});
  CHECK(result.pieces.size() == 1);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

bool same_volume(double a, double b) { return std::abs(a - b) <= 1.0e-9 * std::max(std::abs(a), std::abs(b)); }

// The operation on a body measured since or before its last change: the
// curves integrated in it. The result is not measured, and the volume its
// changes add up to is `volume` and what measuring it gives.
std::size_t curves_of(g::BooleanOp op, const char* what, ShapePtr& body, const ShapePtr& tool, double volume) {
  const std::size_t faces = analysis::faces_integrated();
  const std::size_t before = analysis::curves_integrated();
  const ShapePtr result = one_piece(op, body, tool);
  const std::size_t curves = analysis::curves_integrated() - before;
  CHECK(analysis::faces_integrated() == faces);
  if (!result) {
    return curves;
  }
  std::printf("%s on %d faces: %zu curves integrated\n", what, body->face_count(), curves);
  CHECK(!result->measured());
  const auto added_up = result->volume_by_changes();
  CHECK(added_up.has_value());
  // (Measured on a copy: the next operation goes on from the changes.)
  const g::Shape copy(result->occt());
  const double measured = g::volume(copy);
  CHECK(same_volume(measured, volume));
  if (added_up) {
    CHECK(same_volume((*added_up)[0], measured));
  }
  body = result;
  return curves;
}

// A cut, a hole through all and a stud, one after another, on a plate of
// `rows` x 25 holes: the curves of each.
std::vector<std::size_t> costs(int rows) {
  std::vector<std::size_t> curves;
  // The first cut measures the plate, which nothing has measured yet.
  ShapePtr body = one_piece(g::BooleanOp::Cut, plate(rows), cylinder(340, 20, -1, kThick + 2));
  if (!body) {
    return curves;
  }
  const int faces = body->face_count();
  double volume = (400.0 * 250.0 - (25 * rows + 1) * disc()) * kThick;
  CHECK(same_volume(g::volume(*body), volume));
  volume -= disc() * kThick;
  curves.push_back(curves_of(g::BooleanOp::Cut, "a cut", body, cylinder(340, 40, -1, kThick + 2), volume));

  g::HoleSpec spec;
  spec.feature = "F3";
  spec.positions = {gp_Ax1(gp_Pnt(340, 60, kThick), gp_Dir(0, 0, -1))};
  spec.diameter = 2.0 * kRadius;
  spec.extent = g::HoleExtent::ThroughAll;
  spec.bodies = {body};
  volume -= disc() * kThick;
  curves.push_back(curves_of(g::BooleanOp::Cut, "a hole", body, g::hole_tool(spec), volume));

  volume += disc() * 10.0;
  curves.push_back(curves_of(g::BooleanOp::Join, "a stud", body, cylinder(340, 80, kThick, 10), volume));
  volume += disc() * 10.0;
  curves.push_back(curves_of(g::BooleanOp::Join, "a second stud", body, cylinder(340, 100, kThick, 10), volume));
  // Two more walls of holes, two studs of a wall and a cap each.
  CHECK(body->face_count() == faces + 2 + 4);
  return curves;
}

void test_costs_do_not_grow_with_the_holes() {
  const std::vector<std::size_t> few = costs(4);
  const std::vector<std::size_t> many = costs(20);
  CHECK(few.size() == 4);
  CHECK(few == many);
  for (const std::size_t curves : many) {
    CHECK(curves > 0 && curves <= kFewCurves);
  }
}

// A slot along a row of holes and through the edge of another: the first
// ones go, the walls and outlines of the others are cut in two. A block that
// stands on the plate over other holes changes nothing.
void test_changes_across_holes() {
  ShapePtr body = one_piece(g::BooleanOp::Cut, plate(8), cylinder(340, 20, -1, kThick + 2));
  if (!body) {
    return;
  }
  const g::BooleanResult stood = g::boolean(g::BooleanOp::Cut, {body.get()}, *block(100, 38, kThick, 60, 36, 5));
  CHECK(stood.touched == std::vector<bool>{false} && stood.pieces.empty());

  // From x = 4 to 304 over 25 holes of a row, y from 7 to 26: past the middles
  // of the first row (y = 8), which leaves of each hole the segment below
  // y = 7, over the whole second row (20) and short of the third (32).
  const double segment = kRadius * kRadius * std::acos(1.0 / kRadius) - std::sqrt(kRadius * kRadius - 1.0);
  const double taken = 300.0 * 19.0 - 25.0 * (2.0 * disc() - segment);
  curves_of(g::BooleanOp::Cut, "a slot", body, block(4, 7, -1, 300, 19, kThick + 2),
            (400.0 * 250.0 - 201.0 * disc() - taken) * kThick);
}

} // namespace

MITCAD_BUNDLED_TEST(cut_cost_many_holes) {
  test::guarded("test_costs_do_not_grow_with_the_holes", test_costs_do_not_grow_with_the_holes);
  test::guarded("test_changes_across_holes", test_changes_across_holes);
  if (test::failures == 0) {
    std::puts("test_cut_cost_many_holes: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
