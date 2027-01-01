// SPDX-License-Identifier: MIT
// Balls that lie on each other in a boolean, each closed along another line
// (mitcad#7156, detail::coincident_spheres_on_one_axis).
//
// The case is a lattice cube's middle: a ball of radius 10 with a rod of
// radius 2 through it along the body diagonal (1, -1, 1), revolved from a
// profile in the plane of the diagonal and Y, and turned about Z by a
// Circular Pattern of four. The four balls are one sphere, each closed along
// a half circle in its own profile plane, which runs through the next copy's
// rod. The union left pieces of those lines on the sphere: a joint of a rod
// and the ball in two edges, and a fillet of 2 mm round another joint that
// did not close.
//
// - The copies united and joined to the first, as the pattern makes them:
//   one valid solid of the exact volume, the ball one face trimmed by the
//   eight rod ends, every joint one closed edge, all four balls' names on
//   the face; the eight joints rounded with 2 mm close.
// - Join, Cut and Intersect of two such bodies, and of one and its mirror
//   image (a left-handed sphere), give their exact volumes.
//
// And balls whose poles another body's side passes by a hair (mitcad#8039,
// detail::spheres_turned_off_passing_faces): a cylinder of half the ball's
// radius that nearly touches it from inside, cut and intersected, as made and
// 160 m away; and two balls intersected, valid there too.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Sphere.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/sphere_poles.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/boundary_fill.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/geometry_check.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/transform.hpp"

using namespace mitcad::geometry;

namespace {

constexpr double kPi = test::kPi;
constexpr double kBall = 10.0;
constexpr double kRod = 2.0;
constexpr double kReach = 20.0; // of each rod end from the centre

const gp_Pnt kCentre(0.0, 0.0, 0.0);

// The volume of the ball, and of what one rod end has outside it.
const double kBallVolume = 4.0 / 3.0 * kPi * kBall * kBall * kBall;

double rod_end_volume() {
  const double mouth = std::sqrt(kBall * kBall - kRod * kRod);
  const double cap = kBall - mouth;
  return kPi * kRod * kRod * (kReach - mouth) - kPi * cap * cap * (3.0 * kBall - cap) / 3.0;
}

// The shape with its faces named `<prefix>:f<k>`.
ShapePtr named(const TopoDS_Shape& shape, const std::string& prefix) {
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {prefix + ":f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(shape, names);
}

// The ball with its rod: half its section, in the half plane of the rod's
// axis (1, -1, 1) towards -Y, turned once about the axis. The ball's seam
// is the section's arc.
TopoDS_Shape ball_with_rod() {
  const gp_Vec along(gp_Dir(1.0, -1.0, 1.0));
  const gp_Vec down(0.0, -1.0, 0.0);
  const gp_Vec out(gp_Dir(down - along * down.Dot(along)));
  const auto at = [&](double x, double y) { return kCentre.Translated(along * x + out * y); };
  const double mouth = std::sqrt(kBall * kBall - kRod * kRod);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(at(-kReach, 0.0), at(-kReach, kRod)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(at(-kReach, kRod), at(-mouth, kRod)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(at(-mouth, kRod), at(0.0, kBall), at(mouth, kRod)).Value())
               .Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(at(mouth, kRod), at(kReach, kRod)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(at(kReach, kRod), at(kReach, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(at(kReach, 0.0), at(-kReach, 0.0)).Edge());
  CHECK(wire.IsDone());
  const BRepBuilderAPI_MakeFace profile(wire.Wire(), true);
  CHECK(profile.IsDone());
  return BRepPrimAPI_MakeRevol(profile.Face(), gp_Ax1(kCentre, gp_Dir(along))).Shape();
}

TopoDS_Shape turned(const TopoDS_Shape& shape, double degrees) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(kCentre, gp_Dir(0.0, 0.0, 1.0)), degrees * kPi / 180.0);
  return BRepBuilderAPI_Transform(shape, turn, true).Shape();
}

double volume_of(const TopoDS_Shape& shape) { return mass_properties(Shape(shape)).volume; }

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int count = 0;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool is_sphere(const TopoDS_Face& face) { return BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Sphere; }

// The indices of the shape's faces on a sphere.
std::vector<int> spheres_of(const Shape& shape) {
  std::vector<int> out;
  for (int f = 0; f < shape.face_count(); ++f) {
    if (is_sphere(shape.face(f))) {
      out.push_back(f);
    }
  }
  return out;
}

// The edges of the face other than its seam and poles: their names, and how
// many of them are whole circles.
struct Joints {
  std::vector<std::string> names;
  int closed = 0;
};

Joints joints_of(const Shape& shape, int face) {
  Joints out;
  for (TopExp_Explorer it(shape.face(face), TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, shape.face(face))) {
      continue;
    }
    out.names.push_back(shape.edge_name(shape.edge_index(edge)));
    out.closed += TopExp::FirstVertex(edge).IsSame(TopExp::LastVertex(edge)) ? 1 : 0;
  }
  return out;
}

void test_pattern_of_a_ball_and_its_rod() {
  const TopoDS_Shape body = ball_with_rod();
  CHECK(BRepCheck_Analyzer(body).IsValid());
  CHECK_NEAR_TOL(volume_of(body), kBallVolume + 2.0 * rod_end_volume(), 1e-6);
  const ShapePtr original = named(body, "F2");
  std::vector<ShapePtr> copies;
  std::vector<const Shape*> refs;
  for (int k = 1; k <= 3; ++k) {
    copies.push_back(named(turned(body, 90.0 * k), "F5:inst" + std::to_string(k)));
    refs.push_back(copies.back().get());
  }
  const ShapePtr tool = unite(refs);
  CHECK(tool != nullptr);
  if (!tool) {
    return;
  }
  CHECK_NEAR_TOL(volume_of(tool->occt()), kBallVolume + 6.0 * rod_end_volume(), 1e-6);
  const BooleanResult joined = boolean(BooleanOp::Join, {original.get()}, *tool);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  const Shape& lattice = *joined.pieces.front().shape;
  const std::vector<int> balls = spheres_of(lattice);
  std::printf("coincident spheres: four copies: %d solids, %d faces, %zu on a sphere\n",
              count_of(lattice.occt(), TopAbs_SOLID), lattice.face_count(), balls.size());
  CHECK(BRepCheck_Analyzer(lattice.occt()).IsValid());
  CHECK(count_of(lattice.occt(), TopAbs_SOLID) == 1);
  // The ball, and eight rod ends of a side and a flat end each.
  CHECK(lattice.face_count() == 17);
  CHECK_NEAR_TOL(volume_of(lattice.occt()), kBallVolume + 8.0 * rod_end_volume(), 1e-6);
  CHECK(balls.size() == 1);
  if (balls.size() != 1) {
    return;
  }
  for (const std::string prefix : {"F2:", "F5:inst1:", "F5:inst2:", "F5:inst3:"}) {
    bool found = false;
    for (const std::string& name : lattice.face_names(balls.front())) {
      found = found || name.rfind(prefix, 0) == 0;
    }
    if (!found) {
      std::printf("  no name of %s on the ball\n", prefix.c_str());
    }
    CHECK(found);
  }
  const Joints joints = joints_of(lattice, balls.front());
  std::printf("  %zu edges at the rods, %d of them whole circles\n", joints.names.size(), joints.closed);
  for (const std::string& name : joints.names) {
    std::printf("    %s\n", name.c_str());
  }
  CHECK(joints.names.size() == 8);
  CHECK(joints.closed == 8);
  const ShapePtr rounded = fillet("F6", lattice, joints.names, 2.0);
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  std::printf("  rounded: %d faces, %.3f mm3 more\n", rounded->face_count(),
              volume_of(rounded->occt()) - volume_of(lattice.occt()));
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  CHECK(count_of(rounded->occt(), TopAbs_SOLID) == 1);
  CHECK(rounded->face_count() == 25);
  CHECK(volume_of(rounded->occt()) > volume_of(lattice.occt()));
}

// The volume of `op` of two balls with a rod each whose rods meet only
// inside the ball.
double volume_after(BooleanOp op) {
  switch (op) {
  case BooleanOp::Join:
    return kBallVolume + 4.0 * rod_end_volume();
  case BooleanOp::Cut:
    return 2.0 * rod_end_volume();
  case BooleanOp::Intersect:
    return kBallVolume;
  }
  return 0.0;
}

void test_every_operation() {
  const TopoDS_Shape body = ball_with_rod();
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(kCentre, gp_Dir(0.0, 0.0, 1.0)));
  const ShapePtr original = named(body, "F1");
  const ShapePtr copy = named(turned(body, 90.0), "F2");
  const ShapePtr image = named(BRepBuilderAPI_Transform(body, mirror, true).Shape(), "F3");
  for (const ShapePtr& tool : {copy, image}) {
    for (const BooleanOp op : {BooleanOp::Join, BooleanOp::Cut, BooleanOp::Intersect}) {
      const BooleanResult result = boolean(op, {original.get()}, *tool);
      double volume = 0.0;
      bool valid = !result.pieces.empty();
      for (const BooleanPiece& piece : result.pieces) {
        volume += volume_of(piece.shape->occt());
        valid = valid && BRepCheck_Analyzer(piece.shape->occt()).IsValid();
      }
      std::printf("coincident spheres: %s, operation %d: %zu pieces, %.4f mm3\n", tool == copy ? "turned" : "mirrored",
                  static_cast<int>(op), result.pieces.size(), volume);
      CHECK(valid);
      CHECK_NEAR_TOL(volume, volume_after(op), 1e-6);
    }
  }
  // Boundary Fill's cells: the ball in both bodies, the rod's two ends in
  // the first alone.
  const gp_Pnt on_rod = kCentre.Translated(gp_Vec(gp_Dir(1.0, -1.0, 1.0)) * 15.0);
  const std::vector<BoundaryCell> cells =
      boundary_cells({original.get(), copy.get()}, {gp_Pnt(0.5, 0.2, 0.1), on_rod});
  CHECK(cells.size() == 2);
  if (cells.size() == 2) {
    CHECK_NEAR_TOL(volume_of(cells[0].shape->occt()), kBallVolume, 1e-6);
    CHECK_NEAR_TOL(volume_of(cells[1].shape->occt()), 2.0 * rod_end_volume(), 1e-6);
  }
}

// --- A cylinder that passes beside a ball's poles (mitcad#8039) ---

// Turned about an oblique axis and moved 160 m away.
Affine far_away() {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(kCentre, gp_Dir(1.0, 2.0, 3.0)), 40.0 * kPi / 180.0);
  Affine map;
  for (int row = 0; row < 3; ++row) {
    for (int column = 0; column < 3; ++column) {
      map.linear[static_cast<std::size_t>(row)][static_cast<std::size_t>(column)] = turn.Value(row + 1, column + 1);
    }
  }
  map.translation = {120000.0, -90000.0, 60000.0};
  return map;
}

// How the operands are placed: as they are made, their geometry moved far
// away, or a location far away.
enum class Placing { Made, Copied, Located };

ShapePtr put(const ShapePtr& shape, Placing place) {
  switch (place) {
  case Placing::Copied:
    return transform_shape(*shape, far_away());
  case Placing::Located:
    return move_shape(*shape, far_away());
  case Placing::Made:
    break;
  }
  return shape;
}

const char* place_word(Placing place) {
  return place == Placing::Made ? "as made" : place == Placing::Copied ? "copied far away" : "located far away";
}

ShapePtr ball_of(const std::string& feature, const gp_Pnt& centre, double radius) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Sphere;
  spec.frame.origin = centre;
  spec.a = radius;
  return primitive(spec);
}

ShapePtr cylinder_of(const std::string& feature, const gp_Pnt& base, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = base;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

// What failed, each reason once with its cases. Told when all have run, and
// short: only the last 2000 characters of a failed test's log are kept.
std::vector<std::pair<std::string, std::string>>& failed_cases() {
  static std::vector<std::pair<std::string, std::string>> all;
  return all;
}

void failed_case(const std::string& what, const std::string& why) {
  constexpr std::size_t kLongest = 300;
  const std::string reason = why.substr(0, kLongest);
  for (auto& [known, cases] : failed_cases()) {
    if (known == reason) {
      cases += "; " + what;
      return;
    }
  }
  failed_cases().emplace_back(reason, what);
}

// Why the boolean was refused: its error, and where a ball was turned off a
// face beside its pole, the error with the ball so turned, which came first.
std::string refusal(BooleanOp op, const Shape& target, const Shape& tool, const std::string& error) {
  const std::vector<ShapePtr> turned = detail::spheres_turned_off_passing_faces({&target, &tool});
  if (turned.empty()) {
    return "no ball turned: " + error;
  }
  try {
    boolean(op, {turned.front() ? turned.front().get() : &target}, turned.back() ? *turned.back() : tool);
  } catch (const std::exception& first) {
    return std::string("with the ball turned: ") + first.what();
  }
  return "refused, but not with the ball turned: " + error;
}

// What Check Geometry finds wrong in the case's shape, and each edge whose
// curve lies farther from its curve on a face than the edge's tolerance, by
// how much, at the checker's own points.
void tell_faults(const std::string& what, const Shape& shape) {
  constexpr int kSteps = 22; // BRepLib_ValidateEdge
  std::string faults = "not valid or not right:";
  double widest = 0.0;
  for (int f = 0; f < shape.face_count(); ++f) {
    const TopoDS_Face& face = shape.face(f);
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve in_space(edge);
      const BRepAdaptor_Curve on_face(edge, face);
      double off = 0.0;
      for (int k = 0; k <= kSteps; ++k) {
        const double t = ((kSteps - k) * in_space.FirstParameter() + k * in_space.LastParameter()) / kSteps;
        off = std::max(off, in_space.Value(t).Distance(on_face.Value(t)));
      }
      const double tolerance = BRep_Tool::Tolerance(edge);
      widest = std::max(widest, tolerance);
      if (off > tolerance) {
        char line[160];
        std::snprintf(line, sizeof line, " face %d, edge %d: curves %.3g apart, %.2g over the tolerance;", f,
                      shape.edge_index(edge), off, off - tolerance);
        faults += line;
      }
    }
  }
  for (const CheckFinding& finding : check_geometry(shape).findings) {
    faults += std::string(" ") + check_kind_word(finding.kind) + " " + check_part_word(finding.part) + " " +
              finding.detail + ";";
  }
  char line[60];
  std::snprintf(line, sizeof line, ", the widest edge %.3g", widest);
  failed_case(what + line, faults);
}

// The boolean's volume within a millionth of `expected`, in one valid piece
// that keeps the ball's name.
void check_result(BooleanOp op, const ShapePtr& target, const ShapePtr& tool, double expected,
                  const std::string& what) {
  try {
    const BooleanResult result = boolean(op, {target.get()}, *tool);
    CHECK(result.pieces.size() == 1);
    if (result.pieces.size() != 1) {
      failed_case(what, std::to_string(result.pieces.size()) + " pieces");
    }
    for (const BooleanPiece& piece : result.pieces) {
      const double volume = volume_of(piece.shape->occt());
      const bool valid = BRepCheck_Analyzer(piece.shape->occt()).IsValid();
      const bool right = std::abs(volume - expected) <= 1.0e-6 * expected;
      const bool named = test::faces_named(*piece.shape, "F1:side0") >= 1;
      char line[100];
      std::snprintf(line, sizeof line, ": %.10g mm3, expected %.10g%s%s", volume, expected, valid ? "" : ", not valid",
                    named ? "" : ", without the ball's name");
      std::printf("  %s%s\n", what.c_str(), line);
      CHECK(valid);
      CHECK(right);
      CHECK(named);
      if (!valid || !right || !named) {
        tell_faults(what + line, *piece.shape);
      }
    }
  } catch (const std::exception& error) {
    CHECK(false);
    failed_case(what, refusal(op, *target, *tool, error.what()));
  }
}

// A ball of radius 10 and a cylinder of radius 5 whose side passes the ball's
// skin at (10, 0, 0), and both its poles, by `out`; at `scale` of the size.
// The volumes are integrals of the ball's height over the cylinder's section.
struct Passing {
  double scale;
  double out;
  BooleanOp op;
  double volume;
};

void test_cylinder_beside_the_poles() {
  const Passing cases[] = {
      {1.0, 1.0e-5, BooleanOp::Intersect, 1205.504880157}, {1.0, 2.0e-5, BooleanOp::Intersect, 1205.503546784},
      {0.01, 1.0e-2, BooleanOp::Cut, 0.00298462447258},    {0.01, 1.0e-4, BooleanOp::Cut, 0.002983297325791},
      {1.0, 1.0e-4, BooleanOp::Cut, 2983.297325791},
      // Wholly inside.
      {1.0, -1.0e-4, BooleanOp::Cut, 2983.270659125},      {1.0, -1.0e-6, BooleanOp::Cut, 2983.283857949},
      {0.01, -1.0e-3, BooleanOp::Cut, 0.002983150752521},
  };
  for (const Passing& one : cases) {
    const ShapePtr ball = ball_of("F1", kCentre, kBall * one.scale);
    const ShapePtr cylinder = cylinder_of("F2", gp_Pnt((5.0 + one.out) * one.scale, 0.0, -15.0 * one.scale),
                                          5.0 * one.scale, 30.0 * one.scale);
    for (const Placing place : {Placing::Made, Placing::Copied, Placing::Located}) {
      const std::string what = std::string(one.op == BooleanOp::Cut ? "cut" : "intersect") +
                               " x = " + std::to_string(5.0 + one.out) + " at " + std::to_string(one.scale) + ", " +
                               place_word(place);
      check_result(one.op, put(ball, place), put(cylinder, place), one.volume, what);
    }
  }
  // The ball as the tool, and a ball that has another hole already, whose
  // face is rebuilt round that hole.
  const ShapePtr ball = ball_of("F1", kCentre, kBall);
  const ShapePtr cylinder = cylinder_of("F2", gp_Pnt(5.00001, 0.0, -15.0), 5.0, 30.0);
  check_result(BooleanOp::Intersect, cylinder, ball, 1205.504880157, "the ball as the tool");
  PrimitiveSpec drill;
  drill.feature = "F3";
  drill.kind = PrimitiveKind::Cylinder;
  drill.frame.origin = gp_Pnt(-12.0, 0.0, 0.0);
  drill.frame.x_axis = gp_Dir(0.0, 1.0, 0.0);
  drill.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  drill.a = 1.0;
  drill.c = 7.0;
  const BooleanResult drilled = boolean(BooleanOp::Cut, {ball.get()}, *primitive(drill));
  CHECK(drilled.pieces.size() == 1);
  if (drilled.pieces.size() == 1) {
    const ShapePtr body = drilled.pieces.front().shape;
    check_result(BooleanOp::Cut, body, cylinder, volume_of(body->occt()) - 1205.504880157, "a ball with a hole");
  }
}

// Two balls intersected, then turned and moved far away: valid there too.
void test_lens_of_two_balls_far_away() {
  constexpr double kLens = 167.5516081915;
  const ShapePtr ball = ball_of("F1", kCentre, 10.0);
  const ShapePtr other = ball_of("F2", gp_Pnt(12.0, 0.0, 0.0), 6.0);
  const BooleanResult lens = boolean(BooleanOp::Intersect, {ball.get()}, *other);
  CHECK(lens.pieces.size() == 1);
  if (lens.pieces.size() != 1) {
    return;
  }
  for (const Placing place : {Placing::Made, Placing::Copied, Placing::Located}) {
    const ShapePtr moved = put(lens.pieces.front().shape, place);
    const bool valid = check_geometry(*moved).valid;
    const double volume = volume_of(moved->occt());
    std::printf("  lens %s: %.10g mm3%s\n", place_word(place), volume, valid ? "" : ", not valid");
    CHECK(valid);
    CHECK_NEAR_TOL(volume, kLens, 1e-6 * kLens);
    if (!valid) {
      tell_faults(std::string("lens ") + place_word(place), *moved);
    }
    check_result(BooleanOp::Intersect, put(ball, place), put(other, place), kLens,
                 std::string("two balls ") + place_word(place));
  }
}

} // namespace

MITCAD_BUNDLED_TEST(coincident_spheres) {
  test::guarded("test_pattern_of_a_ball_and_its_rod", test_pattern_of_a_ball_and_its_rod);
  test::guarded("test_every_operation", test_every_operation);
  test::guarded("test_cylinder_beside_the_poles", test_cylinder_beside_the_poles);
  test::guarded("test_lens_of_two_balls_far_away", test_lens_of_two_balls_far_away);
  for (const auto& [reason, cases] : failed_cases()) {
    std::fprintf(stderr, "check failed: %s [%s]\n", reason.c_str(), cases.c_str());
  }
  if (test::failures == 0) {
    std::puts("test_coincident_spheres: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
