// SPDX-License-Identifier: MIT
// A modelled thread's faces whole (ThreadSpec::whole_faces, mitcad#4833):
// the bodies stored in files keep each flank, root and crest of a thread as
// one face over all its turns, where MitCad's thread makes a face a turn.
// With whole_faces the thread joins its pieces (detail::join_surface_pieces
// over the faces named after the thread and the threaded face) and leaves
// the geometry as it was.
//
// Each case is threaded twice, a face a turn and whole: the whole body is
// valid, has fewer faces, the same volume and area (within 1e-7), every
// name of the pieces still finds a face (references to a piece keep
// working), and no two of its thread's faces that meet lie on one surface
// (nothing is left to join). Cases: an M10x1.5 6g bolt 20 long at its
// major diameter (free ends: its grooves run out through both; the
// grooves' faces are then one face per flank and one root, the crest the
// rod's face), an M10x1.5 6H thread through a plate bored to its minor
// diameter (an internal one), and a rod with a rounded G 1 thread
// (mitcad#4160, the profile of some of the threads in the reported
// designs), also with its arcs joined (ThreadOptions::join_arcs,
// mitcad#4964).

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>

#include "../src/face_join.hpp"
#include "../src/thread_options.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/thread.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

struct Diameters {
  double major;
  double minor;
  double pitch;
};

// M10x1.5 of class 6g and 6H, the middles of their tolerances.
constexpr Diameters k6g{9.85, 8.141, 8.928};
constexpr Diameters k6H{10.198, 8.526, 9.116};
// G 1 (Whitworth, 11 threads per inch).
constexpr Diameters kG1{33.069, 30.291, 31.68};

ThreadSpec spec_of(const std::string& face, double pitch, const Diameters& d) {
  ThreadSpec spec;
  spec.feature = "T";
  spec.faces = {face};
  spec.pitch = pitch;
  spec.major = d.major;
  spec.minor = d.minor;
  spec.pitch_diameter = d.pitch;
  return spec;
}

ShapePtr cylinder(const std::string& feature, double radius, double z0, double z1) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = gp_Pnt(0.0, 0.0, z0);
  spec.a = radius;
  spec.c = z1 - z0;
  return primitive(spec);
}

ShapePtr box(const std::string& feature, double side, double z0, double z1) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Box;
  spec.frame.origin = gp_Pnt(-side / 2.0, -side / 2.0, z0);
  spec.a = side;
  spec.b = side;
  spec.c = z1 - z0;
  return primitive(spec);
}

// The faces with a name of the thread `T` (its grooves' faces and the
// threaded face's pieces: `T:thread(<face>)`, `T:low_thread(<face>)#k`,
// `<face>#k`), by index.
std::vector<int> thread_faces(const Shape& body, const std::string& face) {
  std::vector<int> faces;
  for (int i = 0; i < body.face_count(); ++i) {
    bool named = false;
    for (const std::string& name : body.face_names(i)) {
      named = named || name.rfind("T:", 0) == 0 || name.rfind(face + "#", 0) == 0 || name == face;
    }
    if (named) {
      faces.push_back(i);
    }
  }
  return faces;
}

// The faces named after the thread's grooves only (`T:thread(<face>)`,
// numbered or not).
int groove_faces(const Shape& body, const std::string& face) {
  const std::string groove = "T:thread(" + face + ")";
  int count = 0;
  for (int i = 0; i < body.face_count(); ++i) {
    bool named = false;
    for (const std::string& name : body.face_names(i)) {
      named = named || name == groove || name.rfind(groove + "#", 0) == 0;
    }
    count += named ? 1 : 0;
  }
  return count;
}

// The body threaded a face a turn and whole; the checks above. Returns
// the whole body's groove faces (-1 where it did not build).
int check_whole(const char* what, const Shape& body, ThreadSpec spec) {
  const std::string& face = spec.faces.front();
  const ShapePtr pieces = modeled_thread(body, spec);
  spec.whole_faces = true;
  const ShapePtr whole = modeled_thread(body, spec);
  CHECK(pieces != nullptr && whole != nullptr);
  if (pieces == nullptr || whole == nullptr) {
    return -1;
  }
  CHECK(BRepCheck_Analyzer(whole->occt()).IsValid());
  CHECK(whole->face_count() < pieces->face_count());
  const MassProperties a = mass_properties(*pieces);
  const MassProperties b = mass_properties(*whole);
  CHECK(std::abs(a.volume - b.volume) <= 1.0e-7 * a.volume);
  CHECK(std::abs(a.area - b.area) <= 1.0e-7 * a.area);
  // Every piece's name finds a face of the whole body.
  int lost = 0;
  for (int i = 0; i < pieces->face_count(); ++i) {
    for (const std::string& name : pieces->face_names(i)) {
      lost += whole->matching_faces(name).empty() ? 1 : 0;
    }
  }
  CHECK(lost == 0);
  // Nothing left to join.
  const std::vector<int> faces = thread_faces(*whole, face);
  const ShapePtr again = detail::join_surface_pieces(*whole, faces);
  CHECK(again != nullptr && again->face_count() == whole->face_count());
  const int grooves = groove_faces(*whole, face);
  std::printf("%s: %d faces a turn, %d whole (%d of the grooves), volume %.9g, area %.9g\n", what,
              pieces->face_count(), whole->face_count(), grooves, b.volume, b.area);
  return grooves;
}

void test_bolt_whole() {
  // (The rod at the major diameter: its face is the crest.)
  const ShapePtr rod = cylinder("F1", k6g.major / 2.0, 0.0, 20.0);
  const int grooves = check_whole("M10x1.5 6g bolt", *rod, spec_of("F1:side0", 1.5, k6g));
  // Two flanks and a root, each one face from end to end.
  CHECK(grooves == 3);
}

void test_tapped_plate_whole() {
  const BooleanResult bored =
      boolean(BooleanOp::Cut, {box("F1", 30.0, 0.0, 12.0).get()}, *cylinder("F2", k6H.minor / 2.0, -1.0, 13.0));
  CHECK(bored.pieces.size() == 1);
  if (bored.pieces.size() != 1) {
    return;
  }
  const int grooves = check_whole("M10x1.5 6H through a plate", *bored.pieces.front().shape,
                                  spec_of("F2:side0", 1.5, k6H));
  CHECK(grooves == 3);
}

void test_rounded_whole() {
  const double pitch = 25.4 / 11.0;
  ThreadSpec spec = spec_of("F1:side0", pitch, kG1);
  spec.flank_angle = 27.5 * kPi / 180.0;
  spec.rounding = 0.137329 * pitch;
  const ShapePtr rod = cylinder("F1", kG1.major / 2.0, 0.0, 13.0);
  const int grooves = check_whole("G 1 rounded", *rod, spec);
  // The two flanks each one face; the crests' and the roots' arcs, on
  // rational B-spline surfaces, a face a turn as before (same_surface
  // leaves rational pieces apart: joined with their edges they took a
  // rounded thread on a face sized by offsets past the time the .f3d
  // import gives it, mitcad#4833): 2 flanks and 28 arcs' pieces.
  CHECK(grooves == 30);
}

// The rounded G 1 thread with its arcs joined too (ThreadOptions::join_arcs,
// MITCAD_THREAD_JOIN_ARCS=1, mitcad#4964: the comparison that finds what the
// arcs' join costs): the same checks (valid, the same volume and area as a
// face a turn, every piece's name found, nothing left to join), and the
// crests' and roots' arcs whole as well: far fewer groove faces than the 30
// above.
void test_rounded_arcs_joined() {
  const double pitch = 25.4 / 11.0;
  ThreadSpec spec = spec_of("F1:side0", pitch, kG1);
  spec.flank_angle = 27.5 * kPi / 180.0;
  spec.rounding = 0.137329 * pitch;
  const ShapePtr rod = cylinder("F1", kG1.major / 2.0, 0.0, 13.0);
  detail::ThreadOptions options = detail::thread_options();
  options.join_arcs = true;
  const detail::ThreadOptionsScope scope(options);
  const int grooves = check_whole("G 1 rounded, arcs joined", *rod, spec);
  CHECK(grooves > 0 && grooves <= 8);
}

// ThreadOptions::whole off (MITCAD_THREAD_WHOLE=0, mitcad#4987; tested
// here for mitcad#4964): a thread asked for whole faces keeps a face a
// turn, as one not asked.
void test_whole_faces_off() {
  const ShapePtr rod = cylinder("F1", k6g.major / 2.0, 0.0, 20.0);
  ThreadSpec spec = spec_of("F1:side0", 1.5, k6g);
  const ShapePtr pieces = modeled_thread(*rod, spec);
  detail::ThreadOptions options = detail::thread_options();
  options.whole = false;
  const detail::ThreadOptionsScope scope(options);
  spec.whole_faces = true;
  const ShapePtr kept = modeled_thread(*rod, spec);
  CHECK(pieces != nullptr && kept != nullptr);
  if (pieces != nullptr && kept != nullptr) {
    CHECK(kept->face_count() == pieces->face_count());
    CHECK(groove_faces(*kept, "F1:side0") == groove_faces(*pieces, "F1:side0"));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(thread_whole_faces) {
  test::guarded("test_bolt_whole", test::test_bolt_whole);
  test::guarded("test_tapped_plate_whole", test::test_tapped_plate_whole);
  test::guarded("test_rounded_whole", test::test_rounded_whole);
  test::guarded("test_rounded_arcs_joined", test::test_rounded_arcs_joined);
  test::guarded("test_whole_faces_off", test::test_whole_faces_off);
  if (test::failures == 0) {
    std::puts("test_thread_whole_faces: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
