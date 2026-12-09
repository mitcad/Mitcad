// SPDX-License-Identifier: MIT
// Modelled threads of many alike faces (mitcad#3682): a hole feature's
// hundred countersunk M12 holes of one size and depth built the same
// grooves a hundred times. Planned faces alike up to a rigid move (the
// same cylinder, part, ends and spec on another axis) now take moved
// copies of the first such face's tools and screw surfaces; each face's
// band, read from its own pieces, stays its own. Countersunk blind holes
// of one depth (the grooves run out into the countersinks) with one hole
// of another depth in the same thread, and chamfered bosses on the top of
// a block and on its side (an axis turned a quarter turn) with one boss of
// another height: shared, the faces, their names and the volume are those
// of every face building its own tools and of the faces threaded one by
// one, and only the alike faces' tools are copied, counted in
// ThreadCounts. Deep holes whose grooves are cut in batches take moved
// copies of the first hole's later batches too (mitcad#3750).

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>

#include "../src/thread_options.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kH = 0.8660254037844386; // H / P

struct Diameters {
  double major;
  double minor;
  double pitch;
};

// The basic profile of a size (ISO 68-1).
Diameters basic(double d, double pitch) { return {d, d - 1.25 * kH * pitch, d - 0.75 * kH * pitch}; }

ThreadSpec thread_on(const std::string& feature, const std::vector<std::string>& faces, double pitch,
                     const Diameters& d) {
  ThreadSpec spec;
  spec.feature = feature;
  spec.faces = faces;
  spec.pitch = pitch;
  spec.major = d.major;
  spec.minor = d.minor;
  spec.pitch_diameter = d.pitch;
  return spec;
}

// The faces' names of a shape: each face's sorted and joined, all of them
// sorted (the faces' order in the shape aside).
std::vector<std::string> name_lists(const Shape& shape) {
  std::vector<std::string> lists;
  for (int i = 0; i < shape.face_count(); ++i) {
    NameList names = shape.face_names(i);
    std::sort(names.begin(), names.end());
    std::string joined;
    for (const std::string& name : names) {
      joined += name + ";";
    }
    lists.push_back(joined);
  }
  std::sort(lists.begin(), lists.end());
  return lists;
}

double ms_since(std::chrono::steady_clock::time_point start) {
  return std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - start).count();
}

// The thread planned (its tools built on all cores, a stage's in one
// boolean) or face by face, the alike faces' tools shared or not, grooves
// of more than `batch_turns` turns cut in batches.
ShapePtr threaded(const Shape& body, const ThreadSpec& spec, bool planned, bool shared, int batch_turns) {
  detail::ThreadOptions options;
  options.planned = planned;
  options.parallel = planned;
  options.merged = planned;
  options.shared = shared;
  options.batch_turns = batch_turns;
  const detail::ThreadOptionsScope scope(options);
  return modeled_thread(body, spec);
}

// The counts before the thread planned with every face's own tools, after
// it (before the shared one) and after the shared one.
struct SharedCounts {
  detail::ThreadCounts before;
  detail::ThreadCounts middle;
  detail::ThreadCounts after;
};

// The thread on `body` shared, not shared and face by face: the same
// faces, names and volume (within the sweeps' accuracy), every face
// planned ahead, and `copied_faces` faces taking `copied_tools` moved
// tools only when shared.
SharedCounts check_shared(const char* what, const Shape& body, const ThreadSpec& spec, std::size_t copied_faces,
                          std::size_t copied_tools, int batch_turns = detail::ThreadOptions().batch_turns) {
  auto start = std::chrono::steady_clock::now();
  const ShapePtr by_face = threaded(body, spec, false, true, batch_turns);
  const double by_face_ms = ms_since(start);
  const detail::ThreadCounts before = detail::thread_counts();
  start = std::chrono::steady_clock::now();
  const ShapePtr own = threaded(body, spec, true, false, batch_turns);
  const double own_ms = ms_since(start);
  const detail::ThreadCounts middle = detail::thread_counts();
  start = std::chrono::steady_clock::now();
  const ShapePtr shared = threaded(body, spec, true, true, batch_turns);
  const double shared_ms = ms_since(start);
  const detail::ThreadCounts after = detail::thread_counts();
  std::printf("thread alike: %s, %zu faces: face by face %.0f ms, own tools %.0f ms, shared %.0f ms "
              "(%zu faces copied, %zu tools, %zu later batches of %zu)\n",
              what, spec.faces.size(), by_face_ms, own_ms, shared_ms, after.copied_faces - middle.copied_faces,
              after.copied_tools - middle.copied_tools, after.copied_batches - middle.copied_batches,
              after.batched_cuts - middle.batched_cuts);
  CHECK(middle.planned_faces - before.planned_faces == spec.faces.size());
  CHECK(after.planned_faces - middle.planned_faces == spec.faces.size());
  CHECK(after.ordered_faces == before.ordered_faces);
  // Face by face and with every face's own tools nothing is copied.
  CHECK(middle.copied_faces == before.copied_faces);
  CHECK(middle.copied_tools == before.copied_tools);
  CHECK(middle.copied_batches == before.copied_batches);
  CHECK(after.copied_faces - middle.copied_faces == copied_faces);
  CHECK(after.copied_tools - middle.copied_tools == copied_tools);
  // Shared or not, as many later batches are cut.
  CHECK(after.batched_cuts - middle.batched_cuts == middle.batched_cuts - before.batched_cuts);
  for (const ShapePtr& other : {own, by_face}) {
    CHECK(shared->face_count() == other->face_count());
    CHECK(name_lists(*shared) == name_lists(*other));
    CHECK_NEAR_TOL(volume(*shared), volume(*other), 1e-6);
  }
  CHECK(BRepCheck_Analyzer(shared->occt()).IsValid());
  for (const std::string& face : spec.faces) {
    CHECK(!shared->find_faces(face_name(spec.feature, "thread", face)).empty());
  }
  return {before, middle, after};
}

// A block 60 x 60 x `height` from the origin, its faces named
// <feature>:face<k> (the suite's sketch helpers are not in this test's
// bundle).
ShapePtr block_of(const std::string& feature, double height = 20) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 60, 60, height).Shape();
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer f(box, TopAbs_FACE); f.More(); f.Next()) {
    names.push_back({f.Current(), {feature + ":face" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(box, names);
}

void test_alike_countersunk_holes() {
  // As the report's hole feature, smaller: four countersunk blind holes
  // of 5 mm (wider than the M6x1 minor diameter: each gets its band of
  // teeth from its own wall) 12 deep on a 30 mm grid in a block 20 thick,
  // and a fifth one 8 deep of another hole feature, threaded as one
  // thread. The grooves run out into the countersinks. Three holes copy
  // the first one's grooves; the shallower one builds its own.
  const ShapePtr block = block_of("F2");
  HoleSpec holes;
  holes.feature = "F3";
  for (const double x : {15.0, 45.0}) {
    for (const double y : {15.0, 45.0}) {
      holes.positions.push_back(gp_Ax1(gp_Pnt(x, y, 20), gp_Dir(0, 0, -1)));
    }
  }
  holes.type = HoleType::Countersink;
  holes.diameter = 5.0;
  holes.countersink_diameter = 7.5;
  holes.countersink_angle = kPi / 2.0;
  holes.extent = HoleExtent::Distance;
  holes.depth = 12;
  holes.bodies = {block};
  const BooleanResult drilled = boolean(BooleanOp::Cut, {block.get()}, *hole_tool(holes));
  CHECK(drilled.pieces.size() == 1);
  HoleSpec shallow = holes;
  shallow.feature = "F4";
  shallow.positions = {gp_Ax1(gp_Pnt(30, 30, 20), gp_Dir(0, 0, -1))};
  shallow.depth = 8;
  shallow.bodies = {drilled.pieces.at(0).shape};
  const BooleanResult both = boolean(BooleanOp::Cut, {drilled.pieces.at(0).shape.get()}, *hole_tool(shallow));
  CHECK(both.pieces.size() == 1);
  const ShapePtr body = both.pieces.at(0).shape;
  const ThreadSpec spec = thread_on(
      "F5", {"F3:hole0.wall", "F3:hole1.wall", "F3:hole2.wall", "F3:hole3.wall", "F4:hole0.wall"}, 1.0, basic(6, 1));
  check_shared("countersunk holes", *body, spec, 3, 3);
}

// A boss of radius `radius` and height `height` from `base` along `axis`,
// joined to `body`: its side named <feature>:side(c<curve>).
ShapePtr with_boss(const ShapePtr& body, const std::string& feature, int curve, const gp_Pnt& base,
                   const gp_Dir& axis, double radius, double height) {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(gp_Ax2(base, axis), radius, height).Shape();
  std::vector<Shape::NamedFace> names;
  int caps = 0;
  for (TopExp_Explorer f(cylinder, TopAbs_FACE); f.More(); f.Next()) {
    const bool lateral = BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == GeomAbs_Cylinder;
    const std::string name =
        lateral ? feature + ":side(c" + std::to_string(curve) + ")" : feature + ":cap" + std::to_string(caps++);
    names.push_back({f.Current(), {name}});
  }
  const Shape boss(cylinder, names);
  const BooleanResult joined = boolean(BooleanOp::Join, {body.get()}, boss);
  CHECK(joined.pieces.size() == 1);
  return joined.pieces.at(0).shape;
}

void test_alike_bosses_on_turned_axes() {
  // Bosses of radius 4.95 (inside the M10x1.5 crest: each gets its band)
  // 12 high, chamfered at their free ends: three on the top of a block and
  // one on its side, its axis along X (the thread's angle measured from Y
  // there, from X on the top: the move turns the tools a quarter turn
  // about the diagonal), and one 9 high. The side boss and two of the top
  // ones copy the first one's chamfer and grooves.
  ShapePtr body = block_of("P");
  const gp_Dir up(0, 0, 1);
  body = with_boss(body, "A", 5, gp_Pnt(15, 15, 20), up, 4.95, 12);
  body = with_boss(body, "B", 6, gp_Pnt(45, 15, 20), up, 4.95, 12);
  body = with_boss(body, "C", 7, gp_Pnt(15, 45, 20), up, 4.95, 12);
  body = with_boss(body, "D", 8, gp_Pnt(60, 30, 10), gp_Dir(1, 0, 0), 4.95, 12);
  body = with_boss(body, "E", 9, gp_Pnt(45, 45, 20), up, 4.95, 9);
  ThreadSpec spec =
      thread_on("T", {"A:side(c5)", "B:side(c6)", "C:side(c7)", "D:side(c8)", "E:side(c9)"}, 1.5, basic(10, 1.5));
  spec.chamfer = true;
  spec.chamfer_angle = kPi / 4.0;
  spec.chamfer_diameter = 9.0;
  spec.chamfer_ends.assign(spec.faces.size(), {true, true});
  check_shared("bosses", *body, spec, 3, 6);
}

void test_alike_holes_in_batches() {
  // Grooves of many turns cut in batches (mitcad#3750): four countersunk
  // M6x1 holes of 5 mm 30 deep in a block 40 thick (some 30 turns each),
  // their grooves in batches of 16 turns. Three holes copy the first one's
  // grooves, their later batches too: each of the first hole's later
  // batches is built once and its moved copies cut out of the others, as
  // many cuts as with every hole's own batches, the same faces, names and
  // volume.
  const ShapePtr block = block_of("F2", 40);
  HoleSpec holes;
  holes.feature = "F3";
  for (const double x : {15.0, 45.0}) {
    for (const double y : {15.0, 45.0}) {
      holes.positions.push_back(gp_Ax1(gp_Pnt(x, y, 40), gp_Dir(0, 0, -1)));
    }
  }
  holes.type = HoleType::Countersink;
  holes.diameter = 5.0;
  holes.countersink_diameter = 7.5;
  holes.countersink_angle = kPi / 2.0;
  holes.extent = HoleExtent::Distance;
  holes.depth = 30;
  holes.bodies = {block};
  const BooleanResult drilled = boolean(BooleanOp::Cut, {block.get()}, *hole_tool(holes));
  CHECK(drilled.pieces.size() == 1);
  const ShapePtr body = drilled.pieces.at(0).shape;
  const ThreadSpec spec =
      thread_on("F4", {"F3:hole0.wall", "F3:hole1.wall", "F3:hole2.wall", "F3:hole3.wall"}, 1.0, basic(6, 1));
  const SharedCounts counts = check_shared("countersunk holes in batches", *body, spec, 3, 3, 16);
  const std::size_t own = counts.middle.batched_cuts - counts.before.batched_cuts;
  const std::size_t copied = counts.after.copied_batches - counts.middle.copied_batches;
  // Each hole has later batches, three of every four cut from copies.
  CHECK(own >= spec.faces.size());
  CHECK(own % spec.faces.size() == 0);
  CHECK(copied * spec.faces.size() == own * 3);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(thread_alike) {
  test::guarded("test_alike_countersunk_holes", test::test_alike_countersunk_holes);
  test::guarded("test_alike_bosses_on_turned_axes", test::test_alike_bosses_on_turned_axes);
  test::guarded("test_alike_holes_in_batches", test::test_alike_holes_in_batches);
  if (test::failures == 0) {
    std::puts("test_thread_alike: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
