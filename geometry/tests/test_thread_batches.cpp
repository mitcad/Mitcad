// SPDX-License-Identifier: MIT
// Modelled threads of many turns cut in batches of whole turns
// (mitcad#2973): an M1x0.25 thread over the whole side of a 1 mm rod a
// metre long (4000 turns) ran out of memory, every boolean keeping a
// projection grid of each groove face it touched. Consecutive batches meet
// in the groove's section where the one sweep's turns meet: grooves cut in
// small batches give the faces and names of the grooves in one piece and
// their volume within the sweeps' accuracy (right- and left-hand, two
// starts; the faces planned and face by face), and the reported rod a
// metre long ("long", 32 batches) gets its thread within the memory of a
// few batches, with as many faces a turn as a short rod and the exact
// profile's volume. Each later batch's cut takes only the body's faces
// near the batch and tells its pieces inside from those outside by the
// faces at their section edges, never by a point in the whole body
// (mitcad#3081: that took a minute a batch, growing with the turns cut
// before, over half an hour for the metre), also on a hollow rod (one
// solid of two shells), whose cavity stays the result's second shell. The
// tool's faces that can meet no near face of the rod (the grooves' roots
// and tops) stay out of each batch's intersection, the thread the same
// (mitcad#3167).

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>

#include "../src/local_boolean.hpp"
#include "../src/thread_options.hpp"
#include "check.hpp"
#include "bundled_test.hpp"
#include "mitcad/geometry/persist.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/thread.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kTan30 = 0.57735026918962576451;
constexpr double kH = 0.8660254037844386; // H / P
constexpr double kPitch = 0.25;

struct Diameters {
  double major;
  double minor;
  double pitch;
};

// M1x0.25's basic profile (ISO 68-1) moved 0.01 mm into the rod, as a
// class's diameters lie below the basic ones: the rod's side (1 mm) lies
// outside the crest.
Diameters m1() {
  const double shift = 0.02;
  return {1.0 - shift, 1.0 - 1.25 * kH * kPitch - shift, 1.0 - 0.75 * kH * kPitch - shift};
}

// An external thread's section per millimetre of its length: the core and
// the teeth (each P/2 wide at the pitch diameter, its flanks at 30 degrees
// to the radius) swept round the axis, integrated exactly.
double bolt_per_mm(const Diameters& d) {
  const double rp = d.pitch / 2.0;
  const double a = d.minor / 2.0;
  const double b = d.major / 2.0;
  const double c1 = -2.0 * kTan30;
  const double c0 = kPitch / 2.0 - c1 * rp;
  const auto integral = [&](double r) { return c0 * r * r / 2.0 + c1 * r * r * r / 3.0; };
  return kPi * d.minor * d.minor / 4.0 + 2.0 * kPi / kPitch * (integral(b) - integral(a));
}

// A rod of 1 mm diameter standing on XY, `length` long, its side named
// R:side(c1): both its ends are free, so the thread runs out through them.
ShapePtr rod(double length) {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 0.5, length).Shape();
  std::vector<Shape::NamedFace> names;
  int caps = 0;
  for (TopExp_Explorer f(cylinder, TopAbs_FACE); f.More(); f.Next()) {
    const bool side = BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == GeomAbs_Cylinder;
    names.push_back({f.Current(), {side ? std::string("R:side(c1)") : "R:cap" + std::to_string(caps++)}});
  }
  return std::make_shared<Shape>(cylinder, names);
}

ThreadSpec m1_thread(bool right_handed = true, int starts = 1) {
  const Diameters d = m1();
  ThreadSpec spec;
  spec.feature = "T";
  spec.faces = {"R:side(c1)"};
  spec.pitch = kPitch;
  spec.starts = starts;
  spec.major = d.major;
  spec.minor = d.minor;
  spec.pitch_diameter = d.pitch;
  spec.right_handed = right_handed;
  return spec;
}

// The faces' name lists, each sorted, in order.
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

int solid_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer s(shape.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++count;
  }
  return count;
}

double ms_since(std::chrono::steady_clock::time_point start) {
  return std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - start).count();
}

// The thread made with batches of at most `batch_turns` turns, planned or
// face by face.
ShapePtr threaded(const Shape& body, const ThreadSpec& spec, int batch_turns, bool planned) {
  detail::ThreadOptions options;
  options.planned = planned;
  options.parallel = planned;
  options.merged = planned;
  options.batch_turns = batch_turns;
  const detail::ThreadOptionsScope scope(options);
  return modeled_thread(body, spec);
}

void test_batches_as_one_sweep() {
  // A rod 20 mm long: 85 turns of the helix (the grooves run out a pitch
  // past both free ends), one batch by default, three (28, 28 and 29 turns)
  // with batches of 32 turns. Two starts (a lead of two pitches, 44 turns):
  // batches of 16 turns of each start, three.
  struct Case {
    const char* name;
    bool right_handed;
    int starts;
    std::size_t later_batches;
  };
  const Case cases[] = {{"right-hand", true, 1, 2}, {"left-hand", false, 1, 2}, {"two starts", true, 2, 2}};
  const double length = 20.0;
  const ShapePtr body = rod(length);
  for (const Case& c : cases) {
    const ThreadSpec spec = m1_thread(c.right_handed, c.starts);
    for (const bool planned : {true, false}) {
      const auto start = std::chrono::steady_clock::now();
      const ShapePtr whole = threaded(*body, spec, 128, planned);
      const double whole_ms = ms_since(start);
      const detail::ThreadCounts before = detail::thread_counts();
      const auto batched_start = std::chrono::steady_clock::now();
      const ShapePtr batched = threaded(*body, spec, 32, planned);
      const double batched_ms = ms_since(batched_start);
      const detail::ThreadCounts after = detail::thread_counts();
      std::printf("thread batches: %s, %s: %d faces in one piece (%.0f ms), %d in batches (%.0f ms)\n", c.name,
                  planned ? "planned" : "face by face", whole->face_count(), whole_ms, batched->face_count(),
                  batched_ms);
      CHECK(after.batched_cuts - before.batched_cuts == c.later_batches);
      CHECK(solid_count(*batched) == 1);
      CHECK(batched->face_count() == whole->face_count());
      CHECK(name_lists(*batched) == name_lists(*whole));
      // (Each batch's sweep approximates its turns within 1e-6 mm of the
      // helix, as the one piece's does, but apart from it: the volumes
      // differed by 2.5e-7 of the volume, 3e-6 mm3, where that accuracy
      // over the grooves' 100 mm2 of faces allows 1e-4 mm3.)
      CHECK_NEAR_TOL(volume(*batched), volume(*whole), 2e-6);
      CHECK(BRepCheck_Analyzer(batched->occt()).IsValid());
      if (c.starts == 1) {
        // (Two starts of the same pitch take the same material.)
        CHECK_NEAR_TOL(volume(*batched), length * bolt_per_mm(m1()), 2e-5);
      }
      CHECK(!batched->find_faces("T:thread(R:side(c1))").empty());
    }
  }
}

// A rod like rod()'s with a cavity inside (a cylinder of 0.4 mm diameter
// from 5 mm to `length` - 5 mm along the axis): one solid of two shells.
ShapePtr hollow_rod(double length) {
  const TopoDS_Shape outer = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 0.5, length).Shape();
  const TopoDS_Shape inner =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 5.0), gp_Dir(0, 0, 1)), 0.2, length - 10.0).Shape();
  BRepAlgoAPI_Cut cut(outer, inner);
  const TopoDS_Shape hollow = cut.Shape();
  std::vector<Shape::NamedFace> names;
  int caps = 0;
  int ends = 0;
  for (TopExp_Explorer f(hollow, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    std::string name;
    if (surface.GetType() == GeomAbs_Cylinder) {
      name = surface.Cylinder().Radius() > 0.3 ? "R:side(c1)" : "R:cavity";
    } else {
      const double z = surface.Plane().Location().Z();
      name = z < 1.0 || z > length - 1.0 ? "R:cap" + std::to_string(caps++) : "R:cavity_end" + std::to_string(ends++);
    }
    names.push_back({f.Current(), {name}});
  }
  return std::make_shared<Shape>(hollow, names);
}

int shell_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer s(shape.occt(), TopAbs_SHELL); s.More(); s.Next()) {
    ++count;
  }
  return count;
}

void test_hollow_rod() {
  // A rod 60 mm long with a cavity inside (mitcad#3081: a hollow body, one
  // solid of two shells, had every batch's cut go through the whole body):
  // 243 turns in 8 batches of 32, the later ones cut as locally as on the
  // rod without the cavity (the first of them, on a body of fewer faces,
  // by the ordinary boolean on both), the cavity kept as the result's
  // second shell, the thread's faces those of the rod without it and the
  // volume the cavity's less.
  const double length = 60.0;
  const ThreadSpec spec = m1_thread();
  const detail::ThreadCounts solid_before = detail::thread_counts();
  const ShapePtr solid = threaded(*rod(length), spec, 32, true);
  const detail::ThreadCounts solid_after = detail::thread_counts();
  const detail::LocalCounts local_before = detail::local_counts();
  const ShapePtr hollow = threaded(*hollow_rod(length), spec, 32, true);
  const detail::ThreadCounts hollow_after = detail::thread_counts();
  const detail::LocalCounts local_after = detail::local_counts();
  const std::size_t local_solid = solid_after.local_batched_cuts - solid_before.local_batched_cuts;
  const std::size_t local_hollow = hollow_after.local_batched_cuts - solid_after.local_batched_cuts;
  std::printf("thread batches: hollow rod, %d faces, %zu of %zu later batches local (%zu on the solid rod)\n",
              hollow->face_count(), local_hollow, hollow_after.batched_cuts - solid_after.batched_cuts, local_solid);
  CHECK(solid_after.batched_cuts - solid_before.batched_cuts == 7);
  CHECK(hollow_after.batched_cuts - solid_after.batched_cuts == 7);
  CHECK(local_solid >= 5);
  CHECK(local_hollow == local_solid);
  CHECK(local_after.tool_groups_by_point == local_before.tool_groups_by_point);
  CHECK(solid_count(*hollow) == 1);
  CHECK(shell_count(*hollow) == 2);
  CHECK(hollow->face_count() == solid->face_count() + 3);
  CHECK(BRepCheck_Analyzer(hollow->occt()).IsValid());
  const double cavity = kPi * 0.2 * 0.2 * (length - 10.0);
  CHECK_NEAR_TOL(volume(*hollow), volume(*solid) - cavity, 1e-6);
  CHECK(!hollow->find_faces("R:cavity").empty());
  CHECK(!hollow->find_faces("T:thread(R:side(c1))").empty());
}

void test_clear_faces_left_out() {
  // (mitcad#3167) Each later batch's local cut leaves out of its
  // intersection the tool's faces that can meet no near face of the rod:
  // the grooves' roots, wholly inside the side's cylinder by their poles,
  // and the tops wholly outside it. The rod 60 mm long (243 turns in 8
  // batches of 32) gets the same thread either way: its faces, their names
  // and its volume, a valid solid, every later batch cut as locally; and
  // faces are left out, at least ten a later local batch (a batch holds
  // about 30 turns, a root and a top each).
  const double length = 60.0;
  const ThreadSpec spec = m1_thread();
  const ShapePtr body = rod(length);
  const bool was = detail::set_leave_out_clear_faces(false);
  const detail::ThreadCounts all_before = detail::thread_counts();
  const detail::LocalCounts all_local_before = detail::local_counts();
  const ShapePtr all = threaded(*body, spec, 32, true);
  const detail::ThreadCounts all_after = detail::thread_counts();
  const detail::LocalCounts all_local_after = detail::local_counts();
  detail::set_leave_out_clear_faces(true);
  const ShapePtr clear = threaded(*body, spec, 32, true);
  const detail::ThreadCounts clear_after = detail::thread_counts();
  const detail::LocalCounts clear_local_after = detail::local_counts();
  detail::set_leave_out_clear_faces(was);
  const std::size_t local_all = all_after.local_batched_cuts - all_before.local_batched_cuts;
  const std::size_t local_clear = clear_after.local_batched_cuts - all_after.local_batched_cuts;
  const std::size_t left_out = clear_local_after.tool_faces_left_out - all_local_after.tool_faces_left_out;
  std::printf("thread batches: clear faces left out, %d faces, %zu later batches local (%zu with every face), "
              "%zu tool faces left out; in: %zu by a near face not on a cylinder, %zu crossing, %zu unproven, "
              "%zu unbounded\n",
              clear->face_count(), local_clear, local_all, left_out,
              clear_local_after.kept_near_other - all_local_after.kept_near_other,
              clear_local_after.kept_crossing - all_local_after.kept_crossing,
              clear_local_after.kept_unproven - all_local_after.kept_unproven,
              clear_local_after.kept_unbounded - all_local_after.kept_unbounded);
  CHECK(all_local_after.tool_faces_left_out == all_local_before.tool_faces_left_out);
  CHECK(local_all >= 5);
  CHECK(local_clear == local_all);
  CHECK(left_out >= 10 * local_clear);
  CHECK(solid_count(*clear) == 1);
  CHECK(clear->face_count() == all->face_count());
  CHECK(name_lists(*clear) == name_lists(*all));
  CHECK_NEAR_TOL(volume(*clear), volume(*all), 1e-9);
  CHECK(BRepCheck_Analyzer(clear->occt()).IsValid());
}

void test_long_rod() {
  // The reported case's thread, M1x0.25 over the whole side of a 1 mm rod
  // a metre long: 4005 turns of the helix in 32 batches. Short rods of 10
  // and 20 mm (one batch each) give the faces a turn: the long rod has as
  // many (its ends are those of the short ones, its length a whole number
  // of turns), the exact profile's volume, and the process's memory stays
  // within a few GiB (the metre ran out at 4.9 GiB in one cut). Every
  // later batch's cut stays local, and no group of a batch's pieces is
  // classified by a point in the whole body (mitcad#3081): each batch's
  // time stays that of the first ones, the whole thread's grows with its
  // turns.
  //
  // The time outside the metre's timed build is printed too (the short
  // rods, the volume and the name lookup; mitcad#5994: about 40 % of the
  // test's time was outside it). Whether the thread's faces carry their
  // name is asked by matching_faces: find_faces would also order the 16 006
  // faces by measuring each one, which this check does not need.
  const ThreadSpec spec = m1_thread();
  const auto short_start = std::chrono::steady_clock::now();
  const ShapePtr ten = modeled_thread(*rod(10.0), spec);
  const ShapePtr twenty = modeled_thread(*rod(20.0), spec);
  const double short_took = ms_since(short_start);
  const int per_turn_times_40 = twenty->face_count() - ten->face_count();
  CHECK(per_turn_times_40 > 0 && per_turn_times_40 % 40 == 0);

  const double length = 1000.0;
  const detail::ThreadCounts before = detail::thread_counts();
  const detail::LocalCounts local_before = detail::local_counts();
  const auto start = std::chrono::steady_clock::now();
  const ShapePtr long_rod = modeled_thread(*rod(length), spec);
  const double took = ms_since(start);
  const detail::ThreadCounts after = detail::thread_counts();
  const detail::LocalCounts local_after = detail::local_counts();
  const ProcessMemory memory = process_memory();
  std::printf("thread batches: the rod a metre long, %d faces in %.1f s, %zu later batches (%zu local), "
              "%zu groups by a point, peak %.2f GiB\n",
              long_rod->face_count(), took / 1000.0, after.batched_cuts - before.batched_cuts,
              after.local_batched_cuts - before.local_batched_cuts,
              local_after.tool_groups_by_point - local_before.tool_groups_by_point,
              static_cast<double>(memory.peak_resident) / (1024.0 * 1024.0 * 1024.0));
  CHECK(after.batched_cuts - before.batched_cuts == 31);
  CHECK(after.local_batched_cuts - before.local_batched_cuts == 31);
  CHECK(local_after.tool_groups_by_point == local_before.tool_groups_by_point);
  CHECK(solid_count(*long_rod) == 1);
  CHECK(long_rod->face_count() == twenty->face_count() + (1000 - 20) / 10 * per_turn_times_40);
  const auto volume_start = std::chrono::steady_clock::now();
  CHECK_NEAR_TOL(volume(*long_rod), length * bolt_per_mm(m1()), 2e-5);
  const double volume_took = ms_since(volume_start);
  const auto names_start = std::chrono::steady_clock::now();
  CHECK(!long_rod->matching_faces("T:thread(R:side(c1))").empty());
  const double names_took = ms_since(names_start);
  std::printf("thread batches: outside the metre's build: the short rods %.1f s, its volume %.1f s, its thread's "
              "faces by name %.1f s\n",
              short_took / 1000.0, volume_took / 1000.0, names_took / 1000.0);
  std::fflush(stdout);
  if (memory.peak_resident > 0) {
    CHECK(memory.peak_resident < std::size_t{4} * 1024 * 1024 * 1024);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(thread_batches) {
  if (argc > 1 && std::strcmp(argv[1], "long") == 0) {
    test::guarded("test_long_rod", test::test_long_rod);
  } else {
    test::guarded("test_batches_as_one_sweep", test::test_batches_as_one_sweep);
    test::guarded("test_hollow_rod", test::test_hollow_rod);
    test::guarded("test_clear_faces_left_out", test::test_clear_faces_left_out);
  }
  if (test::failures == 0) {
    std::puts("test_thread_batches: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
