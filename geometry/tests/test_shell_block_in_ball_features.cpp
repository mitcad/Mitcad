// SPDX-License-Identifier: MIT
// Blocks with a notch, pads or bosses, kept only where they meet a ball
// centred on the block, shelled inside with no face removed (a closed void)
// (mitcad#4445: the four Shell stress items of mitcad#4320 beside the plain
// block of geometry.shell_block_in_ball).
//
// The ball takes the block's four vertical edges away entirely, as in
// geometry.shell_block_in_ball: the geometry kernel's offset keeps the
// body's topology and its wires crossed themselves. The shell's cavity takes
// the faces on the ball away (the block with its notch, pads or bosses), and
// keeps that body's cavity inside the ball shrunk by the wall. A step of the
// cavity whose hollowed body is not valid no longer stops the steps after it.
//
// - Notch: the 4 x 3 x 2 mm block with a 0.36 x 0.36 mm notch 1 mm deep
//   centred on the top's edge at +Y, a ball 4.92 mm across, a 0.18 mm wall,
//   turned (17 degrees about X, then 31 about Z) and moved 10000 mm along X.
//   The cavity is the block's (3.64 x 2.64 x 1.64) less the notch grown by
//   the wall (0.72 x 0.18 x 1.0), kept inside a ball of radius 2.28.
// - Pads: two 0.36 mm pads side by side on the top, as wide as twice the
//   wall, 0.36 mm tall and 0.00002 mm taller (or 0.00001 mm shorter): they
//   stay solid, the cavity is the plain block's.
// - Bosses: the 60 x 40 x 25 mm block with two bosses 4.8 mm across (their
//   radius the 2.4 mm wall) 4.8 mm tall, overlapping by 0.00001 mm, a ball
//   71.5 mm across at the block's centre, turned and moved far: the bosses
//   stay solid, the cavity is the block 55.2 x 35.2 x 20.2 kept inside a ball
//   of radius 33.35, whose vertical edges the shrunk ball leaves at mid
//   height.
//
// The volumes, integrated over the height (the area of the rectangle kept
// inside the disc at each height, in closed form): notch body 23.797188,
// cavity 15.615074, wall 8.182114 mm3; pads body 23.955303 (shorter:
// 23.955299), cavity 15.744674, wall 8.210629 (8.210625) mm3; bosses body
// 60000.693659, cavity 39240.537999, wall 20760.155661 mm3.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The volume measured about a point near the shape (a body 10000 mm from
// the origin loses digits measured about the origin).
double volume_of(const TopoDS_Shape& shape, const gp_Pnt& about) {
  GProp_GProps props(about);
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

// The placement of the stress item: none, or turned 17 degrees about X,
// then 31 about Z, then moved `along_x` along X.
gp_Trsf placement(bool turned, double along_x) {
  gp_Trsf about_x;
  gp_Trsf about_z;
  gp_Trsf moved;
  if (turned) {
    const double degree = 3.14159265358979323846 / 180.0;
    about_x.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 17.0 * degree);
    about_z.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), 31.0 * degree);
  }
  moved.SetTranslation(gp_Vec(along_x, 0.0, 0.0));
  return moved.Multiplied(about_z.Multiplied(about_x));
}

// A primitive of the kind, its frame at `origin` with the block's axes,
// placed by `t`.
ShapePtr placed(const char* feature, PrimitiveKind kind, const gp_Pnt& origin, double a, double b, double c,
                const gp_Trsf& t) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = kind;
  spec.frame.origin = origin.Transformed(t);
  spec.frame.x_axis = gp_Dir(1.0, 0.0, 0.0).Transformed(t);
  spec.frame.y_axis = gp_Dir(0.0, 1.0, 0.0).Transformed(t);
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

// The body after the operation with the tool; null where it does not give
// one piece.
ShapePtr combined(BooleanOp op, const ShapePtr& body, const ShapePtr& tool) {
  if (!body || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(op, {body.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

struct Point {
  double x;
  double y;
  double z;
};

struct Case {
  const char* name;
  ShapePtr body;
  gp_Trsf t;
  gp_Pnt centre;
  double ball;
  double wall;
  double body_volume;
  double wall_volume;
  double tolerance;
  std::vector<Point> hollow;
  std::vector<Point> solid;
};

void check_case(const Case& c) {
  CHECK(c.body != nullptr);
  if (!c.body) {
    return;
  }
  const gp_Pnt about = c.centre.Transformed(c.t);
  const double body = volume_of(c.body->occt(), about);
  std::printf("%s: body %.6f mm3 (%.6f wanted)\n", c.name, body, c.body_volume);
  CHECK(std::abs(body - c.body_volume) < c.tolerance);
  ShellSpec spec;
  spec.inside = c.wall;
  ShapePtr result;
  try {
    result = shell("F9", *c.body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the shell failed: %s\n", c.name, error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "%s: note: %s\n", c.name, note.c_str());
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  // The outside and the inside of the wall.
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  const double volume = volume_of(wall, about);
  std::printf("%s: wall %.6f mm3 (%.6f wanted)\n", c.name, volume, c.wall_volume);
  CHECK(std::abs(volume - c.wall_volume) < c.tolerance);
  for (const Point& p : c.hollow) {
    const bool hollow = !in_solid(wall, gp_Pnt(p.x, p.y, p.z).Transformed(c.t));
    if (!hollow) {
      std::fprintf(stderr, "%s: solid at (%g, %g, %g), hollow wanted\n", c.name, p.x, p.y, p.z);
    }
    CHECK(hollow);
  }
  for (const Point& p : c.solid) {
    const bool solid = in_solid(wall, gp_Pnt(p.x, p.y, p.z).Transformed(c.t));
    if (!solid) {
      std::fprintf(stderr, "%s: hollow at (%g, %g, %g), the wall wanted\n", c.name, p.x, p.y, p.z);
    }
    CHECK(solid);
  }
  // The inside of the wall on the ball's strips is the ball shrunk by the
  // wall, named as the inside of the wall of the body's faces on the ball.
  int on_ball = 0;
  for (int f = 0; f < result->face_count(); ++f) {
    const BRepAdaptor_Surface surface(result->face(f), false);
    if (surface.GetType() != GeomAbs_Sphere ||
        std::abs(surface.Sphere().Radius() - (c.ball - c.wall)) > 1e-6 * std::max(1.0, c.ball)) {
      continue;
    }
    ++on_ball;
    const auto& names = result->face_names(f);
    CHECK(!names.empty());
    for (const std::string& name : names) {
      CHECK(name.rfind("F9:offset(", 0) == 0);
    }
  }
  CHECK(on_ball > 0);
}

// The 4 x 3 x 2 mm block centred on the origin, resting on Z = 0.
ShapePtr small_block(const gp_Trsf& t) {
  return placed("F1", PrimitiveKind::Box, gp_Pnt(-2.0, -1.5, 0.0), 4.0, 3.0, 2.0, t);
}

// Kept inside the ball 4.92 mm across at the block's centre.
ShapePtr in_small_ball(const ShapePtr& body, const gp_Trsf& t) {
  return combined(BooleanOp::Intersect, body,
                  placed("F5", PrimitiveKind::Sphere, gp_Pnt(0.0, 0.0, 1.0), 2.46, 0.0, 0.0, t));
}

void test_notch_turned_far() {
  Case c;
  c.name = "notch";
  c.t = placement(true, 10000.0);
  const ShapePtr notch = placed("F2", PrimitiveKind::Box, gp_Pnt(-0.18, 1.32, 1.0), 0.36, 0.36, 1.0, c.t);
  c.body = in_small_ball(combined(BooleanOp::Cut, small_block(c.t), notch), c.t);
  c.centre = gp_Pnt(0.0, 0.0, 1.0);
  c.ball = 2.46;
  c.wall = 0.18;
  c.body_volume = 23.797188;
  c.wall_volume = 8.182114;
  c.tolerance = 1e-3;
  // The centre; beside the notch, past the notch grown by the wall (0.42
  // from its side, 0.3 from the block's side).
  c.hollow = {{0.0, 0.0, 1.0}, {0.6, 1.2, 1.5}, {1.6, 1.2, 1.0}};
  // Behind the notch's back and under its floor, 0.09 from them; the wall
  // under the bottom and on the ball's strip.
  c.solid = {{0.0, 1.23, 1.5}, {0.0, 1.41, 0.91}, {0.0, 0.0, 0.09}, {1.896, 1.422, 1.0}};
  check_case(c);
}

// The block with two pads side by side on its top, the second `taller`
// than the first (shorter where negative), kept inside the ball.
Case pads(const char* name, double taller, double body_volume, double wall_volume) {
  Case c;
  c.name = name;
  c.t = placement(false, 0.0);
  const ShapePtr first = placed("F2", PrimitiveKind::Box, gp_Pnt(1.52, -0.18, 2.0), 0.36, 0.36, 0.36, c.t);
  const ShapePtr second =
      placed("F3", PrimitiveKind::Box, gp_Pnt(1.52, 0.18, 2.0), 0.36, 0.36, 0.36 + taller, c.t);
  c.body = in_small_ball(combined(BooleanOp::Join, combined(BooleanOp::Join, small_block(c.t), first), second), c.t);
  c.centre = gp_Pnt(0.0, 0.0, 1.0);
  c.ball = 2.46;
  c.wall = 0.18;
  c.body_volume = body_volume;
  c.wall_volume = wall_volume;
  c.tolerance = 1e-3;
  c.hollow = {{0.0, 0.0, 1.0}, {1.6, 0.0, 1.7}, {1.6, 1.2, 1.0}};
  // The pads, the wall under them, the bottom and the ball's strip.
  c.solid = {{1.7, 0.0, 2.18}, {1.7, 0.36, 2.18}, {1.7, 0.0, 1.91}, {0.0, 0.0, 0.09}, {1.896, 1.422, 1.0}};
  return c;
}

void test_pads_taller() { check_case(pads("pads, the second taller", 0.00002, 23.955303, 8.210629)); }

void test_pads_shorter() { check_case(pads("pads, the second shorter", -0.00001, 23.955299, 8.210625)); }

void test_bosses_turned_far() {
  Case c;
  c.name = "bosses";
  c.t = placement(true, 10000.0);
  const ShapePtr block = placed("F1", PrimitiveKind::Box, gp_Pnt(-30.0, -20.0, 0.0), 60.0, 40.0, 25.0, c.t);
  const ShapePtr first = placed("F2", PrimitiveKind::Cylinder, gp_Pnt(26.0, -2.399995, 25.0), 2.4, 0.0, 4.8, c.t);
  const ShapePtr second = placed("F3", PrimitiveKind::Cylinder, gp_Pnt(26.0, 2.399995, 25.0), 2.4, 0.0, 4.8, c.t);
  const ShapePtr ball = placed("F5", PrimitiveKind::Sphere, gp_Pnt(0.0, 0.0, 12.5), 35.75, 0.0, 0.0, c.t);
  c.body = combined(BooleanOp::Intersect,
                    combined(BooleanOp::Join, combined(BooleanOp::Join, block, first), second), ball);
  c.centre = gp_Pnt(0.0, 0.0, 12.5);
  c.ball = 35.75;
  c.wall = 2.4;
  c.body_volume = 60000.693659;
  c.wall_volume = 20760.155661;
  c.tolerance = 1e-2;
  // The centre, towards a corner, and beside the vertical edge the shrunk
  // ball leaves at mid height (2.7 from both sides, 3.4 from the ball).
  c.hollow = {{0.0, 0.0, 12.5}, {26.0, 16.0, 12.5}, {27.3, 17.3, 12.5}};
  // The bosses, the wall under them, under the bottom and on the ball's
  // strip at a corner.
  c.solid = {{26.0, 2.4, 27.4}, {26.0, -2.4, 27.4}, {26.0, 0.0, 24.0}, {0.0, 0.0, 1.2}, {28.7, 19.14, 12.5}};
  check_case(c);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_block_in_ball_features) {
  test::guarded("test_notch_turned_far", test::test_notch_turned_far);
  test::guarded("test_pads_taller", test::test_pads_taller);
  test::guarded("test_pads_shorter", test::test_pads_shorter);
  test::guarded("test_bosses_turned_far", test::test_bosses_turned_far);
  if (test::failures == 0) {
    std::puts("test_shell_block_in_ball_features: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
