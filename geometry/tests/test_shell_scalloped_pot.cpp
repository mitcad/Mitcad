// SPDX-License-Identifier: MIT
// A pot whose side is covered by hollows, 14 round it in rows staggered by
// half a hollow, shelled 2 mm inside with its top open, Sharp, Tangent Chain
// on (mitcad#7098: a planter's Shell showed its spinner for minutes and was
// never accepted; the design did not come with the report, so this body is
// made after its picture and its timeline: a round tool, moved copies of it
// up the side, patterned round the axis and cut from the body, the body then
// scaled and an edge rounded).
//
// The hollows are balls of one radius R, so that they cover the cylinder
// they are cut from and the side is balls alone, three meeting at each
// corner. The inside of a sharp wall is then exact: the same pot with every
// ball grown by the wall and its floor moved up. So is the wall's volume,
// also with the floor at a thickness of its own, 4 mm (what the reporter
// asked for).
//
// Each ball is cut to the cap of it that reaches the pot before the pot is
// cut (mitcad#7244): whole, every ball crosses 11 to 22 others, mostly far from
// the pot, and those crossings, not the shell, took nearly all of the test's
// time. The volumes of the walls are those of the pots cut with whole balls.
//
// Scaled more along its axis than across, the pot has B-spline faces and no
// such inside: there the wall is measured at the middle of each hollow.
//
// Each case prints the shell's trace where it fails, so that the check's log
// names the step and the faces.

#include <cmath>
#include <chrono>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/transform.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr int kRound = 14;        // hollows round the pot
constexpr double kRowStep = 16.0; // the rows' distance along the axis
constexpr double kRadius = 40.0;  // the cylinder's
constexpr double kBall = 25.0;
constexpr double kBallAt = 61.0; // the balls' centres from the axis
constexpr double kWall = 2.0;
constexpr double kFloor = 4.0;

// The direction of hollow `i` of row `row` round the axis.
double turned(int row, int i) { return (i + 0.5 * (row % 2)) * 2.0 * kPi / kRound; }

// The seconds since `start`.
double seconds_since(std::chrono::steady_clock::time_point start) {
  return std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
}

// The part of the ball round `centre`, which lies `out` from the axis,
// nearer to the axis than `from`: a cap on the ball's own surface, without
// its poles and its seam. With `from` beyond a cylinder round the axis it
// holds all of the ball that lies in the cylinder.
TopoDS_Shape cap(const gp_Pnt& centre, const gp_Dir& out, double ball, double from) {
  // (The ball's seam on its side away from the pot.)
  const TopoDS_Shape whole = BRepPrimAPI_MakeSphere(gp_Ax2(centre, gp_Dir(0.0, 0.0, 1.0), out), ball).Shape();
  const gp_Pnt foot(from * out.X(), from * out.Y(), centre.Z());
  const TopoDS_Shape within = BRepPrimAPI_MakeCylinder(gp_Ax2(foot, out.Reversed()), 2.0 * ball, ball).Shape();
  BRepAlgoAPI_Common common(whole, within);
  CHECK(common.IsDone() && !common.HasErrors());
  TopoDS_Shape solid;
  int solids = 0;
  for (TopExp_Explorer it(common.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
    solid = it.Current();
    ++solids;
  }
  CHECK(solids == 1);
  return solid;
}

// The cylinder from z = `floor` to the last row's height less the balls of
// `rows` rows from z = 0, their radius `grown` larger and the cylinder's
// smaller.
TopoDS_Shape scalloped(int rows, double grown, double floor) {
  const double top = (rows - 1) * kRowStep;
  NCollection_List<TopoDS_Shape> body;
  body.Append(BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, floor), gp_Dir(0.0, 0.0, 1.0)), kRadius - grown,
                                       top - floor)
                  .Shape());
  NCollection_List<TopoDS_Shape> balls;
  for (int row = 0; row < rows; ++row) {
    for (int i = 0; i < kRound; ++i) {
      const double angle = turned(row, i);
      const gp_Dir out(std::cos(angle), std::sin(angle), 0.0);
      const gp_Pnt centre(kBallAt * out.X(), kBallAt * out.Y(), row * kRowStep);
      balls.Append(cap(centre, out, kBall + grown, kRadius - grown + 1.0));
    }
  }
  BRepAlgoAPI_Cut cut;
  cut.SetArguments(body);
  cut.SetTools(balls);
  cut.Build();
  CHECK(cut.IsDone() && !cut.HasErrors());
  return cut.Shape();
}

// Whether the face is a plane square to the axis, and its height.
bool level(const TopoDS_Shape& face, double& z) {
  const BRepAdaptor_Surface surface(TopoDS::Face(face));
  if (surface.GetType() != GeomAbs_Plane || std::abs(surface.Plane().Axis().Direction().Z()) < 1.0 - 1e-9) {
    return false;
  }
  z = surface.Plane().Location().Z();
  return true;
}

// The one solid of a shape, its faces named: F1:top, F1:bottom and
// F1:side(c<k>).
ShapePtr named(const TopoDS_Shape& shape, double top) {
  TopoDS_Shape solid;
  int solids = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    solid = it.Current();
    ++solids;
  }
  CHECK(solids == 1);
  std::vector<Shape::NamedFace> faces;
  int sides = 0;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    double z = 0.0;
    const std::string name = !level(it.Current(), z)      ? "F1:side(c" + std::to_string(++sides) + ")"
                             : std::abs(z - top) < 1e-6 ? std::string("F1:top")
                                                          : std::string("F1:bottom");
    faces.push_back({it.Current(), {name}});
  }
  return std::make_shared<Shape>(solid, faces);
}

ShapePtr pot(int rows) {
  ShapePtr body = named(scalloped(rows, 0.0, 0.0), (rows - 1) * kRowStep);
  // The balls leave nothing of the cylinder.
  CHECK(body->face_count() == rows * kRound + 2);
  return body;
}

double volume_of(const TopoDS_Shape& shape) { return mass_properties(Shape(shape)).volume; }

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  return BRepClass3d_SolidClassifier(shape, point, 1e-7).State() == TopAbs_IN;
}

// The pot's shell with its top open, or null with the trace printed.
ShapePtr shelled(const char* label, const Shape& body, bool own_floor) {
  ShellSpec spec;
  spec.faces = {"F1:top"};
  spec.inside = kWall;
  if (own_floor) {
    ShellFace floor;
    floor.face = "F1:bottom";
    floor.inside = kFloor;
    spec.own = {floor};
  }
  ShapePtr wall;
  std::string said;
  std::vector<std::string> trace;
  {
    const detail::ShellTraceCapture capture;
    try {
      wall = shell("F9", body, spec);
    } catch (const std::exception& error) {
      said = error.what();
    }
    trace = capture.lines();
  }
  CHECK(wall != nullptr);
  bool valid = false;
  if (wall) {
    int solids = 0;
    for (TopExp_Explorer it(wall->occt(), TopAbs_SOLID); it.More(); it.Next()) {
      ++solids;
    }
    valid = solids == 1 && BRepCheck_Analyzer(wall->occt()).IsValid();
    CHECK(valid);
    std::printf("%s: %d faces of %d, volume %.6f\n", label, wall->face_count(), body.face_count(),
                volume_of(wall->occt()));
  }
  // Tangent Chain, on, takes no face but the top: the side meets it at an
  // angle.
  if (!own_floor) {
    bool one = false;
    for (const std::string& line : trace) {
      one = one || line.find(" faces, 1 of them removed") != std::string::npos;
    }
    CHECK(one);
  }
  if (!valid) {
    std::fprintf(stderr, "%s: %s\n", label, said.c_str());
    for (const std::string& line : trace) {
      std::fprintf(stderr, "%s: %s\n", label, line.c_str());
    }
    return nullptr;
  }
  return wall;
}

// The wall of `body` has its exact volume: the body's less that of the pot
// with its balls grown by the wall and its floor at the floor's thickness.
// That is `expected`, the wall's volume in the pot cut with whole balls.
void check_exact(const char* label, const Shape& body, int rows, bool own_floor, double expected) {
  const auto start = std::chrono::steady_clock::now();
  const ShapePtr wall = shelled(label, body, own_floor);
  std::printf("%s: shelled and checked in %.1f s\n", label, seconds_since(start));
  if (!wall) {
    return;
  }
  const auto exact = std::chrono::steady_clock::now();
  const double inside = volume_of(scalloped(rows, kWall, own_floor ? kFloor : kWall));
  std::printf("%s: its exact inside made in %.1f s\n", label, seconds_since(exact));
  CHECK(inside > 0.0);
  CHECK_NEAR_TOL(volume_of(wall->occt()), volume_of(body.occt()) - inside, 1e-4);
  CHECK_NEAR_TOL(volume_of(wall->occt()), expected, 1e-5);
}

constexpr int kRows = 7;

void test_reported_wall(const Shape& body) { check_exact("top open", body, kRows, false, 53833.294145); }

void test_reported_wall_with_a_thicker_floor(const Shape& body) {
  check_exact("floor 4 mm", body, kRows, true, 61473.179655);
}

// Scaled 1.2 along the axis alone: a Scale that turns the balls into
// B-splines.
void test_scaled() {
  const int rows = 3;
  const double along = 1.2;
  Affine map;
  map.linear[2][2] = along;
  const ShapePtr body = transform_shape(*pot(rows), map);
  const ShapePtr wall = shelled("scaled", *body, false);
  if (!wall) {
    return;
  }
  const double top = (rows - 1) * kRowStep * along;
  const TopoDS_Shape& solid = wall->occt();
  CHECK(in_solid(solid, gp_Pnt(0.0, 0.0, 0.5 * kWall)));
  CHECK(!in_solid(solid, gp_Pnt(0.0, 0.0, 1.5 * kWall)));
  CHECK(!in_solid(solid, gp_Pnt(0.0, 0.0, top - 0.1)));
  // The middle of each hollow of the middle row faces straight out.
  const double deepest = kBallAt - kBall;
  for (int i = 0; i < kRound; ++i) {
    const double angle = turned(1, i);
    const auto at = [&](double r) {
      return gp_Pnt(r * std::cos(angle), r * std::sin(angle), kRowStep * along);
    };
    CHECK(!in_solid(solid, at(deepest + 0.1)));
    CHECK(in_solid(solid, at(deepest - 0.1)));
    CHECK(in_solid(solid, at(deepest - kWall + 0.1)));
    CHECK(!in_solid(solid, at(deepest - kWall - 0.1)));
  }
}

int finished() { return failures == 0 ? 0 : 1; }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_scalloped_pot) {
  // One pot for both, made by the first that runs: a shell leaves its body as
  // it is.
  mitcad::geometry::ShapePtr made;
  const auto body = [&made]() -> const mitcad::geometry::Shape& {
    if (!made) {
      const auto start = std::chrono::steady_clock::now();
      made = test::pot(test::kRows);
      std::printf("the pot made in %.1f s\n", test::seconds_since(start));
    }
    return *made;
  };
  test::guarded("test_reported_wall", [&] { test::test_reported_wall(body()); });
  test::guarded("test_reported_wall_with_a_thicker_floor",
                [&] { test::test_reported_wall_with_a_thicker_floor(body()); });
  return test::finished();
}

MITCAD_BUNDLED_TEST(shell_scalloped_pot_scaled) {
  test::guarded("test_scaled", test::test_scaled);
  return test::finished();
}
