// SPDX-License-Identifier: MIT
// A wall put back beside a bevel that ends 0.00009 mm from it (mitcad#6087).
//
// In a reported design a chamfer of 3 mm along a face 2.99991 mm wide goes
// past the face; the wall beyond it is taken away before the geometry
// kernel builds the bevel and put back after it (detail::cut_out_again).
// The kernel gives the bevel's end vertices a tolerance of 1e-4 mm where
// their edges need 1e-7. The boolean took the wall's corner, 0.00009 mm
// away, and the bevel's end for one vertex: the wall ended at one end on the
// bevel's contact line, 0.00009 mm above the bevel, and a later cut down to
// that line left no piece of the wall there, which the file has. On the
// other side of the design the bevel stops 0.00009 mm short of the wall, and
// the strip between the two came to a point.
//
// The test puts such a wall back beside a bevelled block whose bevel's end
// vertices have that tolerance, on both sides of the bevel's end. (The block
// is an extrusion, whose two ends share their vertices: one vertex placed
// twice, with one tolerance.)
// Expected: the wall ends on the bevel all along, or leaves a strip as wide
// at both ends.
// A vertex nearer to the wall than the gap that counts keeps its tolerance,
// as does one that does not reach the wall, and a vertex placed twice keeps
// what either place needs.

#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "../src/cutouts.hpp"
#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kLength = 30.0;    // along the bevel
constexpr double kOffset = 9.17e-5; // from the bevel's end to the wall

// A section (x across the bevel, y up) extruded along +Z.
ShapePtr block(const std::vector<gp_Pnt2d>& points) {
  Region region;
  Loop loop;
  std::string name = "r{";
  for (std::size_t i = 0; i < points.size(); ++i) {
    Segment segment;
    segment.name = "c" + std::to_string(i + 1);
    segment.start = points[i];
    segment.end = points[(i + 1) % points.size()];
    loop.segments.push_back(segment);
    name += (i == 0 ? "" : ",") + segment.name;
  }
  region.loops.push_back(loop);
  region.name = name + "}";
  ExtrudeSpec spec;
  spec.feature = "F1";
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = kLength;
  return mitcad::geometry::extrude(spec);
}

// The block bevelled by 3 mm from (-46, 12) to (-49, 15).
ShapePtr bevelled_block() {
  return block({{-61.75, 0}, {-46, 0}, {-46, 12}, {-49, 15}, {-61.75, 15}});
}

// The vertex at p (null when none is).
TopoDS_Vertex vertex_at(const Shape& shape, const gp_Pnt& p) {
  for (int v = 0; v < shape.vertex_count(); ++v) {
    const TopoDS_Vertex vertex = TopoDS::Vertex(shape.vertex(v));
    if (BRep_Tool::Pnt(vertex).Distance(p) < 1e-9) {
      return vertex;
    }
  }
  return {};
}

// How many vertices lie within 1e-7 mm of p.
int vertices_at(const Shape& shape, const gp_Pnt& p) {
  int count = 0;
  for (int v = 0; v < shape.vertex_count(); ++v) {
    count += BRep_Tool::Pnt(TopoDS::Vertex(shape.vertex(v))).Distance(p) < 1e-7 ? 1 : 0;
  }
  return count;
}

double widest_vertex(const Shape& shape) {
  return BRep_Tool::MaxTolerance(shape.occt(), TopAbs_VERTEX);
}

// The wall x <= wall_x put back onto the bevelled block, the bevel's end
// vertices with the kernel's tolerance.
ShapePtr put_back(double wall_x) {
  // (The body before the chamfer, whose faces name the walls.)
  const ShapePtr input =
      block({{-61.75, 0}, {-46, 0}, {-46, 15}, {wall_x, 15}, {wall_x, 40}, {-61.75, 40}});
  const ShapePtr bevelled = bevelled_block();
  const TopoDS_Vertex end = vertex_at(*bevelled, gp_Pnt(-49, 15, kLength));
  CHECK(!end.IsNull());
  if (end.IsNull()) {
    return nullptr;
  }
  BRep_Builder builder;
  builder.UpdateVertex(end, 1e-4);
  detail::Cutouts cutouts;
  TopoDS_Compound rejoin;
  builder.MakeCompound(rejoin);
  // (The wall is continued down into the block, as fill_overflow does.)
  builder.Add(rejoin, BRepPrimAPI_MakeBox(gp_Pnt(-61.75, 15 - 1.5e-4, 0), gp_Pnt(wall_x, 40, kLength)).Solid());
  cutouts.rejoin = rejoin;
  for (int f = 0; f < input->face_count(); ++f) {
    cutouts.faces.push_back(f);
  }
  cutouts.nearest_names = true;
  const ShapePtr result = detail::cut_out_again(bevelled, cutouts, *input);
  // (The bevelled block given is not changed.)
  CHECK(BRep_Tool::Tolerance(end) >= 1e-4);
  return result;
}

void test_wall_past_the_bevel_s_end_ends_on_the_bevel() {
  const double x = -49 + kOffset;
  const ShapePtr result = put_back(x);
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  std::printf("wall on the bevel: %d faces, vertices up to %.2g mm\n", result->face_count(), widest_vertex(*result));
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  // The foot, the inner side, the bevel, the wall, the top, the outer side
  // and the two ends.
  CHECK(result->face_count() == 8);
  for (const double z : {0.0, kLength}) {
    CHECK(vertices_at(*result, gp_Pnt(x, 15 - kOffset, z)) == 1);
    CHECK(vertices_at(*result, gp_Pnt(-49, 15, z)) == 0);
  }
  CHECK(widest_vertex(*result) < 1e-5);
}

void test_wall_short_of_the_bevel_s_end_leaves_a_strip() {
  const double x = -49 - kOffset;
  const ShapePtr result = put_back(x);
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  std::printf("wall past a strip: %d faces, vertices up to %.2g mm\n", result->face_count(), widest_vertex(*result));
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  // (The strip is the ninth.)
  CHECK(result->face_count() == 9);
  for (const double z : {0.0, kLength}) {
    CHECK(vertices_at(*result, gp_Pnt(x, 15, z)) == 1);
    CHECK(vertices_at(*result, gp_Pnt(-49, 15, z)) == 1);
  }
  CHECK(widest_vertex(*result) < 1e-5);
  GProp_GProps props;
  BRepGProp::VolumeProperties(result->occt(), props, 1e-12, true);
  const double section = 15.75 * 15 - 4.5 + (61.75 + x) * 25;
  CHECK_NEAR_TOL(props.Mass(), section * kLength, 1e-8);
}

// The wall x <= wall_x from z = start to z = end.
TopoDS_Shape wall_up_to(double wall_x, double start, double end) {
  return BRepPrimAPI_MakeBox(gp_Pnt(-61.75, 14, start), gp_Pnt(wall_x, 40, end)).Solid();
}

// The bevel's end vertices given `tolerance`, beside `wall`: at how many
// places they reach across a gap of 1e-5 mm or more, and (in `left`) their
// tolerance once they are cut down.
int reaching_across(const TopoDS_Shape& wall, double tolerance, double& left) {
  left = 0.0;
  const ShapePtr bevelled = bevelled_block();
  const TopoDS_Vertex end = vertex_at(*bevelled, gp_Pnt(-49, 15, kLength));
  CHECK(!end.IsNull());
  if (end.IsNull()) {
    return -1;
  }
  BRep_Builder().UpdateVertex(end, tolerance);
  const int found = detail::vertices_reaching_across(bevelled->occt(), wall, 1e-5, false);
  // (Counting changes nothing.)
  CHECK(BRep_Tool::Tolerance(end) >= tolerance);
  CHECK(detail::vertices_reaching_across(bevelled->occt(), wall, 1e-5, true) == found);
  left = BRep_Tool::Tolerance(end);
  return found;
}

void test_only_vertices_across_a_gap_are_cut_down() {
  double left = 0.0;
  // The wall's upright edges 0.00009 mm away, within the tolerance, at both
  // ends.
  CHECK(reaching_across(wall_up_to(-49 + kOffset, 0, kLength), 1e-4, left) == 2);
  CHECK(left < 1e-6);
  // Out of the vertex's reach.
  CHECK(reaching_across(wall_up_to(-49 + 2e-4, 0, kLength), 1e-4, left) == 0);
  CHECK(left >= 1e-4);
  // Nearer than the gap that counts: one place.
  CHECK(reaching_across(wall_up_to(-49 + 1e-6, 0, kLength), 1e-4, left) == 0);
  CHECK(left >= 1e-4);
}

void test_a_vertex_placed_twice_keeps_what_either_place_needs() {
  // Across a gap at z 0, and 5e-6 mm from the wall (one place) at the other
  // end: the one tolerance still reaches that wall.
  BRep_Builder builder;
  TopoDS_Compound walls;
  builder.MakeCompound(walls);
  builder.Add(walls, wall_up_to(-49 + kOffset, 0, 10));
  builder.Add(walls, wall_up_to(-49 + 5e-6, 20, kLength));
  double left = 0.0;
  CHECK(reaching_across(walls, 1e-4, left) == 1);
  CHECK(left >= 5e-6);
  CHECK(left < 1e-5);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(wall_put_back_beside_bevel) {
  test::guarded("a wall 0.00009 mm past a bevel's end ends on the bevel all along",
                test::test_wall_past_the_bevel_s_end_ends_on_the_bevel);
  test::guarded("a wall 0.00009 mm short of a bevel's end leaves a strip as wide at both ends",
                test::test_wall_short_of_the_bevel_s_end_leaves_a_strip);
  test::guarded("only vertices that reach across a gap are cut down",
                test::test_only_vertices_across_a_gap_are_cut_down);
  test::guarded("a vertex placed twice keeps what either place needs",
                test::test_a_vertex_placed_twice_keeps_what_either_place_needs);
  if (test::failures == 0) {
    std::puts("test_wall_put_back_beside_bevel: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
