// SPDX-License-Identifier: MIT
// A modelled thread's faces whole (ThreadSpec::whole_faces, mitcad#4833):
// the bodies stored in files keep each flank, root and crest of a thread as
// one face over all its turns, where MitCad's thread makes a face a turn.
// With whole_faces the thread joins its pieces (detail::join_surface_pieces
// over the faces named after the thread and the threaded face) and leaves
// the geometry as it was.
//
// Each case is threaded twice, a face a turn and whole: the whole body is
// valid, has fewer faces, the same volume and area (within 1e-7), the same
// centre of mass (within 1e-4 of its size, mitcad#5395), every
// name of the pieces still finds a face (references to a piece keep
// working), and no two of its thread's faces that meet lie on one surface
// (nothing is left to join). Cases: an M10x1.5 6g bolt 20 long at its
// major diameter (free ends: its grooves run out through both; the
// grooves' faces are then one face per flank and one root, the crest the
// rod's face), and a rod with a rounded G 1 thread (mitcad#4160, the
// profile of some of the threads in the reported designs) with its arcs
// joined (ThreadOptions::join_arcs, mitcad#4964). The pieces of an M10x1.5
// 6H thread through a plate bored to its minor diameter joined as the
// thread joins them, checked before (join_surface_pieces' pieces_checked,
// mitcad#5395), give the faces of the join checked in full. Blind holes cut
// beside the plate's whole thread into the face it starts from are valid
// under OCCT's whole check, the check where they changed counting the faces
// it checked only as neighbours (mitcad#5491).

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <gp_Pnt.hxx>

#include "../src/face_join.hpp"
#include "../src/thread_options.hpp"
#include "../src/util.hpp"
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

// How far the whole body's centre of mass may lie from the body's of a
// face a turn, relative to the cube root of its volume (mitcad#5395): ten
// times tighter than the .f3d import's match of a result with the file's
// history (Sig::matches, 1e-3). With a rounded thread's arcs joined the
// import measured the bodies' centres 0.13 to 0.16 mm apart (6.7e-3) at the
// same volume and area, and both of a design's rounded threads fell back;
// the arcs joined are checked with it too (mitcad#5398).
constexpr double kCentre = 1.0e-4;

// The body threaded a face a turn and whole; the checks above, and the
// centres of mass within kCentre. Returns the whole body's groove faces (-1
// where it did not build).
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
  const double off = a.center.Distance(b.center);
  const double size = std::cbrt(std::abs(a.volume));
  std::printf("%s: centres of mass %.3g mm apart (%.3g of the size)\n", what, off, off / size);
  if (off > kCentre * size) {
    std::fprintf(stderr, "%s: the whole body's centre of mass lies %.3g mm from the pieces' (%.3g of the size)\n", what,
                 off, off / size);
  }
  CHECK(off <= kCentre * size);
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

// The rounded G 1 thread with its arcs joined too (ThreadOptions::join_arcs,
// mitcad#4964, the default since mitcad#5517): the same checks (valid, the
// same volume and area as a face a turn, the same centre of mass within
// kCentre, every piece's name found, nothing left to join), and the crests'
// and roots' arcs whole as well: 2 flanks, 4 arcs and the crest's cylinder.
// Its centre lay 0.0115 mm (5.3e-4 of
// the size) off a face a turn's while the measure left out the helix's
// knots: the arcs, joined over all their turns, were integrated along the
// helix in one piece, wrong about any point off the axis (mitcad#5398).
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
  CHECK(grooves == 7);
}

// The join as the thread makes it, its pieces checked first
// (join_surface_pieces' `pieces_checked`, mitcad#5395: the faces it joins
// checked without crossing their outlines with each other again), against
// the join checked in full: an internal thread's pieces through a plate
// bored to its minor diameter (the crest the bore's wall over every turn,
// as a tapped hole's), the same faces, and the body valid under OCCT's
// whole check.
void test_join_pieces_checked() {
  const BooleanResult bored =
      boolean(BooleanOp::Cut, {box("F1", 30.0, 0.0, 12.0).get()}, *cylinder("F2", k6H.minor / 2.0, -1.0, 13.0));
  CHECK(bored.pieces.size() == 1);
  if (bored.pieces.size() != 1) {
    return;
  }
  const ShapePtr pieces = modeled_thread(*bored.pieces.front().shape, spec_of("F2:side0", 1.5, k6H));
  CHECK(pieces != nullptr);
  if (pieces == nullptr) {
    return;
  }
  CHECK(BRepCheck_Analyzer(pieces->occt()).IsValid());
  const std::vector<int> faces = thread_faces(*pieces, "F2:side0");
  const ShapePtr full = detail::join_surface_pieces(*pieces, faces);
  const ShapePtr checked = detail::join_surface_pieces(*pieces, faces, false, true);
  CHECK(full != nullptr && checked != nullptr);
  if (full == nullptr || checked == nullptr) {
    return;
  }
  CHECK(checked->face_count() < pieces->face_count());
  CHECK(checked->face_count() == full->face_count());
  CHECK(BRepCheck_Analyzer(checked->occt()).IsValid());
  const MassProperties a = mass_properties(*full);
  const MassProperties b = mass_properties(*checked);
  CHECK(std::abs(a.volume - b.volume) <= 1.0e-9 * a.volume);
  std::printf("join with the pieces checked: %d faces a turn, %d joined\n", pieces->face_count(),
              checked->face_count());
}

// A blind hole's tool beside the plate's bore: a cylinder of `radius` on
// the axis through (x, 0), from z0 to z1.
ShapePtr cylinder_at(const std::string& feature, double x, double radius, double z0, double z1) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = gp_Pnt(x, 0.0, z0);
  spec.a = radius;
  spec.c = z1 - z0;
  return primitive(spec);
}

// (mitcad#5491) Cuts into the face a tapped hole's thread whole over all its
// turns starts from (a second tapped hole on the same face, a pattern's
// copies of it): the boolean checks where its result changed, and the
// thread's faces there, kept as they were, meet the changed top at a
// vertex. They are checked as the checker checks them but for whether
// their outlines cross (the crest's two long helices, intersected with each
// other again, took a second at every such cut). The results are valid
// under OCCT's whole check, and the check counts faces it checked only as
// such neighbours. A tool the checker found valid gives its faces the
// result keeps as they were (a blind hole's bottom, turned over in the
// cut): more faces among the neighbours.
void test_cut_beside_whole_thread() {
  const BooleanResult bored =
      boolean(BooleanOp::Cut, {box("F1", 30.0, 0.0, 12.0).get()}, *cylinder("F2", k6H.minor / 2.0, -1.0, 13.0));
  CHECK(bored.pieces.size() == 1);
  if (bored.pieces.size() != 1) {
    return;
  }
  ThreadSpec spec = spec_of("F2:side0", 1.5, k6H);
  spec.whole_faces = true;
  const ShapePtr threaded = modeled_thread(*bored.pieces.front().shape, spec);
  CHECK(threaded != nullptr);
  if (threaded == nullptr) {
    return;
  }
  CHECK(threaded->checked_valid().value_or(false));
  CHECK(groove_faces(*threaded, "F2:side0") == 3);

  // A blind hole beside the bore, its tool not checked.
  const ShapePtr plain_tool = cylinder_at("F3", 9.0, 2.0, 6.0, 13.0);
  const detail::ChecksWhereChanged before = detail::checks_where_changed();
  const BooleanResult plain = boolean(BooleanOp::Cut, {threaded.get()}, *plain_tool);
  const detail::ChecksWhereChanged after = detail::checks_where_changed();
  CHECK(plain.pieces.size() == 1);
  if (plain.pieces.size() != 1) {
    return;
  }
  CHECK(BRepCheck_Analyzer(plain.pieces.front().shape->occt()).IsValid());
  CHECK(plain.pieces.front().shape->face_count() == threaded->face_count() + 2);
  CHECK(after.checks > before.checks);
  const std::size_t near_plain = after.nearby - before.nearby;
  const std::size_t faces_plain = after.faces - before.faces;
  CHECK(near_plain > 0);
  CHECK(static_cast<int>(faces_plain) < plain.pieces.front().shape->face_count());

  // The same hole on the other side of the bore, its tool found valid.
  const ShapePtr valid_tool = cylinder_at("F3", -9.0, 2.0, 6.0, 13.0);
  valid_tool->set_checked_valid(true);
  const detail::ChecksWhereChanged before_valid = detail::checks_where_changed();
  const BooleanResult valid = boolean(BooleanOp::Cut, {threaded.get()}, *valid_tool);
  const detail::ChecksWhereChanged after_valid = detail::checks_where_changed();
  CHECK(valid.pieces.size() == 1);
  if (valid.pieces.size() != 1) {
    return;
  }
  CHECK(BRepCheck_Analyzer(valid.pieces.front().shape->occt()).IsValid());
  CHECK(valid.pieces.front().shape->face_count() == threaded->face_count() + 2);
  const std::size_t near_valid = after_valid.nearby - before_valid.nearby;
  CHECK(near_valid > near_plain);
  std::printf("cuts beside the whole thread: %zu faces checked, %zu of them as neighbours (tool found valid: %zu)\n",
              faces_plain, near_plain, near_valid);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(thread_whole_faces) {
  test::guarded("test_bolt_whole", test::test_bolt_whole);
  test::guarded("test_rounded_arcs_joined", test::test_rounded_arcs_joined);
  test::guarded("test_join_pieces_checked", test::test_join_pieces_checked);
  test::guarded("test_cut_beside_whole_thread", test::test_cut_beside_whole_thread);
  if (test::failures == 0) {
    std::puts("test_thread_whole_faces: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
