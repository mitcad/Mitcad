// SPDX-License-Identifier: MIT
// The outline of a whole body seen along a direction (mitcad#8213): one
// closed loop of whole lines and arcs whatever steps and pockets the body
// has, a loop more for each opening right through it, round edges seen edge
// on as the lines they cover.
#include <algorithm>
#include <cmath>
#include <iterator>
#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/body_outline.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

ShapePtr one_piece(BooleanOp op, const ShapePtr& target, const ShapePtr& tool) {
  const BooleanResult result = boolean(op, {target.get()}, *tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.front().shape;
}

std::vector<ModelCurve> of_kind(const std::vector<ModelCurve>& curves, ModelCurveKind kind) {
  std::vector<ModelCurve> out;
  std::copy_if(curves.begin(), curves.end(), std::back_inserter(out),
               [kind](const ModelCurve& c) { return c.kind == kind; });
  return out;
}

// Whether one of the lines runs between the two points seen along Z.
bool runs(const std::vector<ModelCurve>& lines, double x0, double y0, double x1, double y1) {
  const auto is = [](const gp_Pnt& p, double x, double y) { return std::hypot(p.X() - x, p.Y() - y) <= 1e-6; };
  return std::any_of(lines.begin(), lines.end(), [&](const ModelCurve& c) {
    return (is(c.start, x0, y0) && is(c.end, x1, y1)) || (is(c.start, x1, y1) && is(c.end, x0, y0));
  });
}

// A plate 40 x 20 with a round end about (40, 10), a block on its first
// half; bored through at (10, 10) when asked, with a blind pocket at (30, 10).
ShapePtr stepped(bool bored) {
  const ShapePtr plate = one_piece(BooleanOp::Join, extrude("F1", {rectangle(1, 0.0, 0.0, 40.0, 20.0)}, 0.0, 5.0),
                                   extrude("F2", {circle(5, 40.0, 10.0, 10.0)}, 0.0, 5.0));
  const ShapePtr body =
      one_piece(BooleanOp::Join, plate, extrude("F3", {rectangle(6, 0.0, 0.0, 20.0, 20.0)}, 5.0, 9.0));
  if (!bored) {
    return body;
  }
  const ShapePtr open = one_piece(BooleanOp::Cut, body, extrude("F4", {circle(10, 10.0, 10.0, 3.0)}, -1.0, 10.0));
  return one_piece(BooleanOp::Cut, open, extrude("F5", {circle(11, 30.0, 10.0, 4.0)}, 2.0, 6.0));
}

void check_profile(const std::vector<ModelCurve>& curves) {
  const std::vector<ModelCurve> lines = of_kind(curves, ModelCurveKind::Line);
  CHECK(lines.size() == 3);
  CHECK(runs(lines, 0.0, 0.0, 40.0, 0.0));
  CHECK(runs(lines, 40.0, 20.0, 0.0, 20.0));
  CHECK(runs(lines, 0.0, 20.0, 0.0, 0.0));
  int arcs = 0;
  for (const ModelCurve& c : of_kind(curves, ModelCurveKind::Conic)) {
    if (!c.closed) {
      ++arcs;
      CHECK_NEAR_TOL(c.major, 10.0, 1e-6);
      CHECK_NEAR_TOL(c.minor, 10.0, 1e-6);
      CHECK_NEAR_TOL(c.last - c.first, std::acos(-1.0), 1e-6);
      CHECK(std::hypot(c.center.X() - 40.0, c.center.Y() - 10.0) <= 1e-6);
    }
  }
  CHECK(arcs == 1);
}

void steps_openings_and_pockets() {
  for (const double z : {1.0, -1.0}) {
    const std::vector<ModelCurve> plain = body_outline(*stepped(false), gp_Dir(0.0, 0.0, z));
    CHECK(plain.size() == 4);
    check_profile(plain);
    const std::vector<ModelCurve> bored = body_outline(*stepped(true), gp_Dir(0.0, 0.0, z));
    CHECK(bored.size() == 5);
    check_profile(bored);
    int circles = 0;
    for (const ModelCurve& c : of_kind(bored, ModelCurveKind::Conic)) {
      if (c.closed) {
        ++circles;
        CHECK_NEAR_TOL(c.major, 3.0, 1e-6);
        CHECK(std::hypot(c.center.X() - 10.0, c.center.Y() - 10.0) <= 1e-6);
      }
    }
    CHECK(circles == 1);
  }
}

// Seen square to its axis a cylinder is a rectangle, its ends' circles edge
// on; at an angle two lines and two half ellipses; a sphere a circle.
void curved_faces() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = gp_Pnt(3.0, -6.0, 12.0);
  spec.frame.x_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.frame.y_axis = gp_Dir(1.0, 1.0, 0.0);
  spec.a = 3.0;
  spec.c = 20.0;
  const ShapePtr cylinder = primitive(spec);
  const std::vector<ModelCurve> side = body_outline(*cylinder, gp_Dir(1.0, 1.0, 0.0));
  CHECK(side.size() == 4);
  double round = 0.0;
  for (const ModelCurve& c : side) {
    CHECK(c.kind == ModelCurveKind::Line);
    round += c.start.Distance(c.end);
  }
  CHECK_NEAR_TOL(round, 2.0 * (20.0 + 6.0), 1e-5);

  const gp_Vec tilted = gp_Vec(spec.frame.normal()) + gp_Vec(gp_Dir(1.0, 1.0, 0.0));
  const std::vector<ModelCurve> angled = body_outline(*cylinder, gp_Dir(tilted));
  CHECK(angled.size() == 4);
  CHECK(of_kind(angled, ModelCurveKind::Line).size() == 2);
  for (const ModelCurve& c : of_kind(angled, ModelCurveKind::Conic)) {
    CHECK_NEAR_TOL(c.major, 3.0, 1e-6);
    CHECK_NEAR_TOL(c.minor, 3.0 * std::sqrt(0.5), 1e-6);
  }

  spec.kind = PrimitiveKind::Sphere;
  const std::vector<ModelCurve> sphere = body_outline(*primitive(spec), gp_Dir(1.0, 2.0, 3.0));
  CHECK(sphere.size() == 1);
  CHECK(sphere.front().closed);
  CHECK_NEAR_TOL(sphere.front().major, 3.0, 1e-6);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(body_outline) {
  test::guarded("steps_openings_and_pockets", test::steps_openings_and_pockets);
  test::guarded("curved_faces", test::curved_faces);
  return test::failures == 0 ? 0 : 1;
}
