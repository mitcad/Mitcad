// SPDX-License-Identifier: MIT
// A ball and a ring swept along an ellipse, joined, cut and intersected
// (mitcad#7741). A reported design ended MitCad on Linux while it opened, in
// the merge of faces and edges after such a Join: the C library found its
// heap damaged when the merge asked for memory. The writes that damaged it
// were OCCT's, inserting knots into a border curve of the ring's surface (port
// patch 7741; geometry.port.7741 has them by themselves, as whether a ring
// shows them hangs on the last digits of where its surface starts). The bodies
// here are built as that design builds them, with MitCad's own sweep and
// revolution, in the reported sizes:
//
// - join_cut_intersect: each operation once, against the volumes that the two
//   bodies and their union must add up to, each result one valid solid with
//   the faces' names. The ctest geometry.swept_ring_ball_memory runs this
//   part under valgrind, where it is installed: a write outside a block, or
//   to one already freed, fails there with the place that made it, also
//   when nothing goes wrong that a plain run would notice.
// - older_start: the ring as MitCad before 0.97 made it, each side in two
//   faces, for the designs saved then; the same solid, also with the ball
//   joined.
// - beside_a_mesher: the operations again and again while another thread
//   copies and meshes another body, as the application meshes the bodies that
//   are done while it computes the next; the results the same each time.

#include <atomic>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <thread>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/revolve.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/sketch_ref.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The ring's path: an ellipse about the origin in the xy plane.
constexpr double kMajor = 27.4;
constexpr double kMinor = 22.4;
// Its profile, in the xz plane at the path's start (-kMajor, 0, 0): an arc
// bulging outwards through the start, a small arc tangent to it at each end,
// and straight lines at the top, the bottom and the ring's inside.
constexpr double kBulge = 18.0;
constexpr double kCorner = 5.0;
constexpr double kHalfHeight = 9.0;
constexpr double kBeside = 2.0; // the small arcs end this far outside their centres
constexpr double kDepth = 11.5;
// The ball, its centre, and the radius of the flat that cuts it off along y.
constexpr double kBall = 14.0;
constexpr double kBallY = 17.9;
constexpr double kBallZ = 3.0;
constexpr double kFlat = 12.0;

// mm3: the ring and the union as OCCT's own pipe and fuse of the same
// curves give them.
constexpr double kRingVolume = 22554.7;
constexpr double kUnionVolume = 27826.6;
constexpr double kSwept = 1e-4;  // relative: another sweep's approximation of the walls
constexpr double kAddsUp = 1e-5; // relative: the sums of the results' volumes

// The ball's: the ball up to the flat, `h` past its centre.
double ball_volume() {
  const double h = std::sqrt(kBall * kBall - kFlat * kFlat);
  return kPi * (kBall * kBall * (h + kBall) - (h * h * h + kBall * kBall * kBall) / 3.0);
}

Segment line(const std::string& name, const gp_Pnt2d& start, const gp_Pnt2d& end) {
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::Line;
  segment.start = start;
  segment.end = end;
  return segment;
}

Segment arc(const std::string& name, const gp_Pnt2d& center, double radius, double from, double to) {
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::Arc;
  segment.center = center;
  segment.radius = radius;
  segment.start_angle = from;
  segment.end_angle = to;
  return segment;
}

Region region(const std::vector<Segment>& segments) {
  Loop loop;
  loop.segments = segments;
  Region made;
  made.name = "r1";
  made.loops.push_back(loop);
  return made;
}

const std::vector<std::string>& ring_sides() {
  static const std::vector<std::string> names{"top", "upper", "bulge", "lower", "bottom", "inside"};
  return names;
}

// The path's centre lies `off_plane` from the profile's plane along y. With
// `older` the ring is made as before MitCad 0.97.
ShapePtr ring(double off_plane = 0.0, bool older = false) {
  // The bulge's centre, and the upper small arc's: inside the bulge by its
  // radius, its end at the top kBeside further out.
  const double center = kBulge - kMajor;
  const double up = std::sqrt(kCorner * kCorner - kBeside * kBeside);
  const double z = kHalfHeight - up;
  const double reach = kBulge - kCorner;
  const double x = center - std::sqrt(reach * reach - z * z);
  const double tangent = std::asin(z / reach); // the contact's turn from -x
  const double ends = std::atan2(up, -kBeside);
  const double inside = kDepth - kMajor;
  SweepSpec spec;
  spec.feature = "F5";
  spec.frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.regions = {region({
      line("top", gp_Pnt2d(inside, kHalfHeight), gp_Pnt2d(x - kBeside, kHalfHeight)),
      arc("upper", gp_Pnt2d(x, z), kCorner, ends, kPi - tangent),
      arc("bulge", gp_Pnt2d(center, 0.0), kBulge, kPi - tangent, kPi + tangent),
      arc("lower", gp_Pnt2d(x, -z), kCorner, kPi + tangent, 2.0 * kPi - ends),
      line("bottom", gp_Pnt2d(x - kBeside, -kHalfHeight), gp_Pnt2d(inside, -kHalfHeight)),
      line("inside", gp_Pnt2d(inside, -kHalfHeight), gp_Pnt2d(inside, kHalfHeight)),
  })};
  ModelCurve ellipse;
  ellipse.kind = ModelCurveKind::Conic;
  ellipse.center = gp_Pnt(0.0, off_plane, 0.0);
  ellipse.normal = gp_Dir(0.0, 0.0, 1.0);
  ellipse.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  ellipse.major = kMajor;
  ellipse.minor = kMinor;
  ellipse.first = 0.0;
  ellipse.last = 2.0 * kPi;
  ellipse.closed = true;
  spec.path = {{"c2", ellipse}};
  spec.extent1 = 1.0; // once round from the start, nothing backwards
  spec.extent2 = 0.0;
  spec.older_start = older;
  return sweep(spec);
}

ShapePtr ball() {
  // Half the ball's section in the yz plane, turned about its straight side.
  const double flat = std::sqrt(kBall * kBall - kFlat * kFlat);
  RevolveSpec spec;
  spec.feature = "F9";
  spec.frame.origin = gp_Pnt(0.0, kBallY, kBallZ);
  spec.frame.x_axis = gp_Dir(0.0, 1.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.regions = {region({
      arc("round", gp_Pnt2d(0.0, 0.0), kBall, std::atan2(kFlat, flat), kPi),
      line("axis", gp_Pnt2d(-kBall, 0.0), gp_Pnt2d(flat, 0.0)),
      line("flat", gp_Pnt2d(flat, 0.0), gp_Pnt2d(flat, kFlat)),
  })};
  spec.axis = gp_Ax1(gp_Pnt(0.0, kBallY, kBallZ), gp_Dir(0.0, 1.0, 0.0));
  spec.angle1 = 2.0 * kPi;
  return revolve(spec);
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int n = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// The operation's one piece, a valid solid; null after a failed check.
ShapePtr one_solid(BooleanOp op, const Shape& target, const Shape& tool) {
  // (Qualified: Windows' headers have a type `boolean`.)
  const BooleanResult result = mitcad::geometry::boolean(op, {&target}, tool);
  CHECK(result.pieces.size() == 1);
  if (result.pieces.size() != 1) {
    return nullptr;
  }
  const ShapePtr piece = result.pieces.front().shape;
  CHECK(count(piece->occt(), TopAbs_SOLID) == 1);
  CHECK(BRepCheck_Analyzer(piece->occt()).IsValid());
  return piece;
}

void test_join_cut_intersect() {
  const ShapePtr target = ring();
  const ShapePtr tool = ball();
  const double whole = volume(*target);
  const double added = volume(*tool);
  CHECK_NEAR_TOL(whole, kRingVolume, kSwept);
  CHECK_NEAR_TOL(added, ball_volume(), 1e-6);
  const int faces = count(target->occt(), TopAbs_FACE);

  const ShapePtr joined = one_solid(BooleanOp::Join, *target, *tool);
  const ShapePtr cut = one_solid(BooleanOp::Cut, *target, *tool);
  const ShapePtr common = one_solid(BooleanOp::Intersect, *target, *tool);
  if (!joined || !cut || !common) {
    return;
  }
  CHECK_NEAR_TOL(volume(*joined), kUnionVolume, kSwept);
  CHECK_NEAR_TOL(volume(*joined) + volume(*common), whole + added, kAddsUp);
  CHECK_NEAR_TOL(volume(*cut) + volume(*common), whole, kAddsUp);
  // What later features refer to is there by its name: every side of the
  // ring, the ball's round side and its flat.
  for (const std::string& name : ring_sides()) {
    CHECK(!joined->find_faces("F5:side(" + name + ")").empty());
    CHECK(!cut->find_faces("F5:side(" + name + ")").empty());
  }
  CHECK(!joined->find_faces("F9:side(round)").empty());
  CHECK(!joined->find_faces("F9:side(flat)").empty());
  CHECK(!cut->find_faces("F9:side(round)").empty());
  // The operations left their inputs as they were.
  CHECK(count(target->occt(), TopAbs_FACE) == faces);
  CHECK_NEAR_TOL(volume(*target), whole, 1e-12);
  CHECK_NEAR_TOL(volume(*tool), added, 1e-12);
}

// A path whose start lies a rounding off the profile's plane, as the reported
// one's does, ends on the plane's other side, by the last digits of a sine.
void test_older_start() {
  constexpr double kRounding = -1.0e-30;
  const std::string bulge = "F5:side(bulge)";
  const ShapePtr now = ring(kRounding);
  const ShapePtr older = ring(kRounding, true);
  // Now one face to a side, then two, cut half way round.
  CHECK(now->find_faces(bulge).size() == 1);
  CHECK(older->find_faces(bulge).size() == 2);
  CHECK(older->find_faces(bulge + "#0").size() == 1);
  CHECK(older->find_faces(bulge + "#1").size() == 1);
  CHECK(count(older->occt(), TopAbs_SOLID) == 1);
  CHECK(BRepCheck_Analyzer(older->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*now), kRingVolume, kSwept);
  CHECK_NEAR_TOL(volume(*older), kRingVolume, kSwept);
  // A path that starts on the plane itself was one piece then too.
  CHECK(ring(0.0, true)->find_faces(bulge).size() == 1);
  // The ball lies on one half of the ring alone; the other stays a face.
  if (const ShapePtr joined = one_solid(BooleanOp::Join, *older, *ball())) {
    CHECK_NEAR_TOL(volume(*joined), kUnionVolume, kSwept);
    CHECK(joined->find_faces(bulge).size() >= 2);
  }
}

void test_beside_a_mesher() {
  constexpr int kTimes = 10;
  const ShapePtr target = ring();
  const ShapePtr tool = ball();
  const ShapePtr other = ring(); // a body of its own, sharing nothing with them

  std::atomic<bool> done{false};
  std::atomic<int> meshed{0};
  std::atomic<int> unmeshed{0};
  std::thread mesher([&other, &done, &meshed, &unmeshed] {
    do {
      try {
        const ShapePtr copy = independent_copy(*other);
        const BRepMesh_IncrementalMesh mesh(copy->occt(), 0.05, false, 0.3, false);
        if (!mesh.IsDone()) {
          ++unmeshed;
        }
      } catch (...) {
        ++unmeshed;
      }
      ++meshed;
    } while (!done.load());
  });

  // (A failure that throws must not leave the thread running.)
  try {
    for (const BooleanOp op : {BooleanOp::Join, BooleanOp::Cut, BooleanOp::Intersect}) {
      int faces = 0;
      double held = 0.0;
      for (int i = 0; i < kTimes; ++i) {
        const ShapePtr piece = one_solid(op, *target, *tool);
        if (!piece) {
          break;
        }
        if (i == 0) {
          faces = count(piece->occt(), TopAbs_FACE);
          held = volume(*piece);
        } else {
          CHECK(count(piece->occt(), TopAbs_FACE) == faces);
          CHECK_NEAR_TOL(volume(*piece), held, 1e-9);
        }
      }
    }
  } catch (...) {
    done = true;
    mesher.join();
    throw;
  }
  done = true;
  mesher.join();
  CHECK(meshed.load() > 0);
  CHECK(unmeshed.load() == 0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(swept_ring_ball) {
  test::guarded("join_cut_intersect", test::test_join_cut_intersect);
  test::guarded("older_start", test::test_older_start);
  test::guarded("beside_a_mesher", test::test_beside_a_mesher);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("a ball and a ring swept along an ellipse, joined, cut and intersected: ok\n");
  return 0;
}
