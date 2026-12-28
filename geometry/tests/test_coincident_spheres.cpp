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

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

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
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/query.hpp"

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

} // namespace

MITCAD_BUNDLED_TEST(coincident_spheres) {
  test::guarded("test_pattern_of_a_ball_and_its_rod", test_pattern_of_a_ball_and_its_rod);
  test::guarded("test_every_operation", test_every_operation);
  if (test::failures == 0) {
    std::puts("test_coincident_spheres: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
