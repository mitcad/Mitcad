// SPDX-License-Identifier: MIT
// A surface body cut by a solid (mitcad#8126, GitHub mitcad/Mitcad#2145): an
// open cylinder and an extrusion across it. Before, Cut knew the solids of
// its result only: a surface the tool came near counted as cut away whole.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/removed.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "mitcad/geometry/surfaces.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kRadius = 30.0;
constexpr double kHeight = 100.0;

double area(const g::Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape.occt(), props);
  return props.Mass();
}

double area(const g::BooleanResult& result) {
  double sum = 0.0;
  for (const g::BooleanPiece& piece : result.pieces) {
    sum += area(*piece.shape);
  }
  return sum;
}

bool on(const g::Shape& shape, const gp_Pnt& point) {
  const BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), shape.occt());
  return distance.IsDone() && distance.Value() < 1.0e-6;
}

// How many faces of the shape bear the name.
int named(const g::Shape& shape, const std::string& name) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const g::NameList& names = shape.face_names(i);
    count += std::find(names.begin(), names.end(), name) != names.end() ? 1 : 0;
  }
  return count;
}

// An extrusion of the regions along z, or across it: along y with the
// profile in x and z, along x with the profile in y and z.
enum class Along { X, Y, Z };

g::ShapePtr extrusion(const std::string& feature, const std::vector<g::Region>& regions, Along along, double start,
                      double end) {
  g::ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = regions;
  if (along != Along::Z) {
    spec.frame.x_axis = along == Along::Y ? gp_Dir(1, 0, 0) : gp_Dir(0, 1, 0);
    spec.frame.y_axis = gp_Dir(0, 0, 1);
    spec.direction = along == Along::Y ? gp_Dir(0, 1, 0) : gp_Dir(1, 0, 0);
  }
  spec.start = start;
  spec.end = end;
  return g::extrude(spec);
}

g::Region named_region(g::Region region, const std::string& name) {
  region.name = name;
  for (g::Loop& loop : region.loops) {
    for (std::size_t i = 0; i < loop.segments.size(); ++i) {
      loop.segments[i].name = "c" + std::to_string(i + 1);
    }
  }
  return region;
}

g::Region rectangle_at(double x, double y, double width, double height) {
  return named_region(g::rectangle_region(x, y, width, height), "r1");
}

// The upright cylinder of the report, open at both ends; its seam at y = 0
// on the side of x > 0.
g::ShapePtr open_cylinder() {
  const g::ShapePtr made =
      extrusion("F2", {named_region(g::circle_region(0, 0, kRadius), "r1")}, Along::Z, 0.0, kHeight);
  return g::open_faces(*made, "F2", {"start", "end"});
}

const double kWhole = 2.0 * kPi * kRadius * kHeight;

// What a tool 2 `half` wide and `height` high takes of one wall.
double window(double half, double height) { return 2.0 * std::asin(half / kRadius) * kRadius * height; }

// The pieces are valid surfaces with faces of the sheet alone.
void check_sheets(const g::BooleanResult& cut) {
  for (const g::BooleanPiece& piece : cut.pieces) {
    CHECK(!TopExp_Explorer(piece.shape->occt(), TopAbs_SOLID).More());
    CHECK(BRepCheck_Analyzer(piece.shape->occt()).IsValid());
    CHECK(piece.sources == std::vector<std::size_t>{0});
    for (int i = 0; i < piece.shape->face_count(); ++i) {
      CHECK(!piece.shape->face_names(i).empty());
      for (const std::string& name : piece.shape->face_names(i)) {
        CHECK(name.rfind("F4", 0) != 0);
      }
    }
  }
}

g::BooleanResult cut_by(const g::Shape& sheet, const g::Shape& tool) {
  g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {&sheet}, tool);
  check_sheets(cut);
  return cut;
}

void test_an_extrusion_across_an_open_cylinder_opens_both_walls() {
  const g::ShapePtr sheet = open_cylinder();
  // 154 in all, half each way, as reported.
  const g::ShapePtr tool = extrusion("F4", {rectangle_at(-10, 40, 20, 20)}, Along::Y, -77.0, 77.0);
  const g::BooleanResult cut = cut_by(*sheet, *tool);
  CHECK(cut.touched == std::vector<bool>{true});
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const g::Shape& left = *cut.pieces.front().shape;
  CHECK_NEAR_TOL(area(left), kWhole - 2.0 * window(10, 20), 1e-6);
  // One face still, under its name without a number, with two rims and two
  // openings to pick.
  CHECK(left.face_count() == 1);
  CHECK(named(left, "F2:side(c1)") == 1);
  CHECK(g::open_boundaries(left).size() == 4);
  for (const double side : {-1.0, 1.0}) {
    CHECK(!on(left, gp_Pnt(0, side * kRadius, 50)));
    CHECK(on(left, gp_Pnt(0, side * kRadius, 39)));
    CHECK(on(left, gp_Pnt(0, side * kRadius, 61)));
    CHECK(on(left, gp_Pnt(side * kRadius, 0, 50)));
    CHECK(on(left, gp_Pnt(0, side * kRadius, 0)));
    CHECK(on(left, gp_Pnt(0, side * kRadius, kHeight)));
  }
  // What a preview marks as removed: the two parts of the walls.
  const g::BooleanResult removed = g::removed_material(*sheet, left, 1.0e-4);
  CHECK_NEAR_TOL(area(removed), 2.0 * window(10, 20), 1e-6);
  // The surface itself stays as it was.
  CHECK_NEAR_TOL(area(*sheet), kWhole, 1e-9);
}

void test_the_tool_s_own_ends_count() {
  const g::ShapePtr sheet = open_cylinder();
  // It ends inside the cylinder: the near wall alone.
  const g::BooleanResult near =
      cut_by(*sheet, *extrusion("F4", {rectangle_at(-10, 40, 20, 20)}, Along::Y, 0.0, 77.0));
  CHECK(near.pieces.size() == 1);
  CHECK_NEAR_TOL(area(near), kWhole - window(10, 20), 1e-6);
  // The same through the wall with the seam, and on to the other one.
  for (const double start : {0.0, -77.0}) {
    const g::BooleanResult seam =
        cut_by(*sheet, *extrusion("F4", {rectangle_at(-10, 40, 20, 20)}, Along::X, start, 77.0));
    CHECK(seam.pieces.size() == 1);
    CHECK_NEAR_TOL(area(seam), kWhole - (start < 0.0 ? 2.0 : 1.0) * window(10, 20), 1e-6);
    CHECK(!seam.pieces.empty() && !on(*seam.pieces.front().shape, gp_Pnt(kRadius, 0, 50)));
    CHECK(!seam.pieces.empty() && named(*seam.pieces.front().shape, "F2:side(c1)") == 1);
  }
  // A tube leaves the disc inside its hole.
  g::Region ring = named_region(g::circle_region(0, 0, 10), "r1");
  ring.loops.push_back(named_region(g::circle_region(0, 0, 5), "r2").loops.front());
  ring.loops.back().segments.front().name = "c2";
  const g::ShapePtr box = extrusion("F2", {rectangle_at(-20, -20, 40, 40)}, Along::Z, 0.0, 10.0);
  const g::ShapePtr flat = g::open_faces(*box, "F2", {"start", "side"});
  const g::BooleanResult disc = cut_by(*flat, *extrusion("F4", {ring}, Along::Z, 5.0, 15.0));
  CHECK(disc.pieces.size() == 2);
  CHECK_NEAR_TOL(area(disc), 1600.0 - 75.0 * kPi, 1e-6);
}

void test_parts_left_apart_are_pieces_and_a_body_s_sheets_stay_together() {
  // A band taken out all round: two rings.
  const g::ShapePtr sheet = open_cylinder();
  const g::ShapePtr band = extrusion("F4", {rectangle_at(-40, 40, 80, 20)}, Along::Y, -77.0, 77.0);
  const g::BooleanResult rings = cut_by(*sheet, *band);
  CHECK(rings.pieces.size() == 2);
  CHECK_NEAR_TOL(area(rings), kWhole * 0.8, 1e-6);
  for (const g::BooleanPiece& piece : rings.pieces) {
    CHECK_NEAR_TOL(area(*piece.shape), kWhole * 0.4, 1e-6);
  }
  // A body of the two rings, one of them opened: one piece, both rings.
  if (rings.pieces.size() == 2) {
    const g::ShapePtr both = g::compound({rings.pieces[0].shape.get(), rings.pieces[1].shape.get()});
    const g::BooleanResult opened =
        cut_by(*both, *extrusion("F4", {rectangle_at(-10, 70, 20, 10)}, Along::Y, 0.0, 77.0));
    CHECK(opened.pieces.size() == 1);
    CHECK_NEAR_TOL(area(opened), kWhole * 0.8 - window(10, 10), 1e-6);
  }
}

void test_a_miss_or_a_touch_is_no_full_cover() {
  const g::ShapePtr sheet = open_cylinder();
  const auto untouched = [&](const g::Shape& tool) {
    const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {sheet.get()}, tool);
    return cut.pieces.empty() && cut.touched == std::vector<bool>{false};
  };
  // Inside the cylinder without reaching it, then a face tangent to it.
  CHECK(untouched(*extrusion("F4", {rectangle_at(-10, 40, 20, 20)}, Along::Y, -20.0, 20.0)));
  CHECK(untouched(*extrusion("F4", {rectangle_at(-10, 40, 20, 20)}, Along::Y, kRadius, 77.0)));
  // The whole surface inside the tool: touched, nothing left.
  const g::BooleanResult covered = g::boolean(
      g::BooleanOp::Cut, {sheet.get()}, *extrusion("F4", {rectangle_at(-40, -10, 80, 120)}, Along::Y, -77.0, 77.0));
  CHECK(covered.pieces.empty() && covered.touched == std::vector<bool>{true});
}

void test_a_face_on_the_tool_s_boundary_stays_whole() {
  // A box open at the top, 40 x 40 x 20, and a tool from its bottom's plane
  // up through one wall: the wall is notched down to the bottom, which only
  // touches the tool and stays one face.
  const g::ShapePtr box = extrusion("F2", {rectangle_at(-20, -20, 40, 40)}, Along::Z, 0.0, 20.0);
  const g::ShapePtr tray = g::open_faces(*box, "F2", {"end"});
  const g::ShapePtr tool = extrusion("F4", {rectangle_at(-5, 0, 10, 40)}, Along::Z, 0.0, 10.0);
  const g::BooleanResult cut = cut_by(*tray, *tool);
  CHECK(cut.pieces.size() == 1);
  CHECK_NEAR_TOL(area(cut), 1600.0 + 4.0 * 800.0 - 100.0, 1e-6);
  if (cut.pieces.size() == 1) {
    CHECK(cut.pieces.front().shape->face_count() == 5);
    CHECK(named(*cut.pieces.front().shape, "F2:start(r1)") == 1);
  }
  // On the wall two solids of one tool share, a surface is inside the two.
  const g::ShapePtr below = extrusion("F4", {rectangle_at(-10, -10, 20, 20)}, Along::Z, -10.0, 0.0);
  const g::ShapePtr above = extrusion("F4", {rectangle_at(-10, -10, 20, 20)}, Along::Z, 0.0, 10.0);
  const g::ShapePtr bottom = g::open_faces(*box, "F2", {"end", "side"});
  CHECK_NEAR_TOL(area(cut_by(*bottom, *g::compound({below.get(), above.get()}))), 1600.0 - 400.0, 1e-6);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(sheet_cut) {
  mitcad::geometry::enable_input_checks(true);
  test::guarded("test_an_extrusion_across_an_open_cylinder_opens_both_walls",
                test::test_an_extrusion_across_an_open_cylinder_opens_both_walls);
  test::guarded("test_the_tool_s_own_ends_count", test::test_the_tool_s_own_ends_count);
  test::guarded("test_parts_left_apart_are_pieces_and_a_body_s_sheets_stay_together",
                test::test_parts_left_apart_are_pieces_and_a_body_s_sheets_stay_together);
  test::guarded("test_a_miss_or_a_touch_is_no_full_cover", test::test_a_miss_or_a_touch_is_no_full_cover);
  test::guarded("test_a_face_on_the_tool_s_boundary_stays_whole",
                test::test_a_face_on_the_tool_s_boundary_stays_whole);
  if (test::failures == 0) {
    std::puts("test_sheet_cut: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
