// SPDX-License-Identifier: MIT
// A solid put together from faces given with their shared edges
// (mitcad#6787). Two cones that meet in a sharp circular crease, closed by a
// plane at each end, are a valid solid of the closed form's volume whose
// faces carry their names, and a cylinder cuts through its crease. A missing
// face, an edge off its face and an edge off its vertex are refused.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/exact_body.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace {

using mitcad::geometry::BooleanOp;
using mitcad::geometry::exact_body;
using mitcad::geometry::ExactBodySpec;
using mitcad::geometry::ExactCurveKind;
using mitcad::geometry::ExactEdge;
using mitcad::geometry::ExactFace;
using mitcad::geometry::ExactSurfaceKind;
using mitcad::geometry::ExactUse;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

constexpr double kTurn = 2.0 * test::kPi;
// The radius at the crease and at both ends, and each half's height.
constexpr double kCrease = 20.0;
constexpr double kEnd = 14.0;
constexpr double kHeight = 8.0;

double slant() { return std::hypot(kCrease - kEnd, kHeight); }

ExactEdge circle(double z, double radius, int vertex) {
  ExactEdge edge;
  edge.curve.kind = ExactCurveKind::Circle;
  edge.curve.origin = gp_Pnt(0.0, 0.0, z);
  edge.curve.radius = radius;
  edge.last = kTurn;
  edge.vertices = {vertex, vertex};
  return edge;
}

ExactEdge line(const gp_Pnt& from, const gp_Pnt& to, int first, int last) {
  ExactEdge edge;
  edge.curve.origin = from;
  edge.curve.direction = gp_Dir(gp_Vec(from, to));
  edge.last = from.Distance(to);
  edge.vertices = {first, last};
  return edge;
}

// An edge of a loop with its straight run on the face, at the edge's own
// parameters.
ExactUse use(int edge, bool reversed, double last, const gp_Pnt2d& from, const gp_Pnt2d& to) {
  ExactUse result;
  result.edge = edge;
  result.reversed = reversed;
  result.params = {0.0, last};
  result.points = {from, to};
  return result;
}

ExactUse use(int edge) {
  ExactUse result;
  result.edge = edge;
  return result;
}

ExactFace plane(const std::string& name, double z, int edge, bool reversed) {
  ExactFace face;
  face.name = name;
  face.surface.origin = gp_Pnt(0.0, 0.0, z);
  face.loops.push_back({use(edge)});
  face.reversed = reversed;
  return face;
}

ExactFace cone(const std::string& name, double z, const gp_Dir& axis) {
  ExactFace face;
  face.name = name;
  face.surface.kind = ExactSurfaceKind::Cone;
  face.surface.origin = gp_Pnt(0.0, 0.0, z);
  face.surface.axis = axis;
  face.surface.radius = kEnd;
  face.surface.half_angle = std::atan2(kCrease - kEnd, kHeight);
  return face;
}

// Edges: the lower end, the crease, the upper end, the lower and the upper
// seam. Both cones grow towards the crease.
ExactBodySpec creased() {
  ExactBodySpec spec;
  spec.tolerance = 1.0e-6;
  const gp_Pnt low(kEnd, 0.0, -kHeight);
  const gp_Pnt middle(kCrease, 0.0, 0.0);
  const gp_Pnt high(kEnd, 0.0, kHeight);
  spec.vertices = {low, middle, high};
  spec.edges = {circle(-kHeight, kEnd, 0), circle(0.0, kCrease, 1), circle(kHeight, kEnd, 2), line(low, middle, 0, 1),
                line(middle, high, 1, 2)};
  const double l = slant();
  ExactFace lower = cone("F1:side(1)", -kHeight, gp_Dir(0.0, 0.0, 1.0));
  lower.loops.push_back({use(0, false, kTurn, {0.0, 0.0}, {kTurn, 0.0}), use(3, false, l, {kTurn, 0.0}, {kTurn, l}),
                         use(1, true, kTurn, {0.0, l}, {kTurn, l}), use(3, true, l, {0.0, 0.0}, {0.0, l})});
  // Seen from the other end its circles run the other way.
  ExactFace upper = cone("F1:side(2)", kHeight, gp_Dir(0.0, 0.0, -1.0));
  upper.loops.push_back({use(2, true, kTurn, {kTurn, 0.0}, {0.0, 0.0}), use(4, true, l, {kTurn, l}, {kTurn, 0.0}),
                         use(1, false, kTurn, {kTurn, l}, {0.0, l}), use(4, false, l, {0.0, l}, {0.0, 0.0})});
  spec.faces = {plane("F1:cap(1)", -kHeight, 0, true), plane("F1:cap(2)", kHeight, 2, false), lower, upper};
  return spec;
}

double solid_volume(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

void test_cones_meet_in_a_sharp_crease() {
  const ShapePtr body = exact_body(creased());
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(body->face_count() == 4);
  for (const char* name : {"F1:cap(1)", "F1:cap(2)", "F1:side(1)", "F1:side(2)"}) {
    CHECK(body->find_faces(name).size() == 1);
  }
  const double half = test::kPi * kHeight / 3.0 * (kCrease * kCrease + kCrease * kEnd + kEnd * kEnd);
  const double volume = solid_volume(*body);
  CHECK(std::abs(volume - 2.0 * half) < 1.0e-6 * half);
  // The body is one the other operations take.
  BRepPrimAPI_MakeCylinder cylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 3.0, 40.0);
  const Shape tool(cylinder.Shape());
  const auto cut = mitcad::geometry::boolean(BooleanOp::Cut, {body.get()}, tool);
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() == 1) {
    const Shape& holed = *cut.pieces.front().shape;
    CHECK(BRepCheck_Analyzer(holed.occt()).IsValid());
    CHECK(solid_volume(holed) < volume - 9.0 * test::kPi * 15.0);
  }
}

void test_what_does_not_fit_is_refused() {
  ExactBodySpec open = creased();
  open.faces.erase(open.faces.begin());
  CHECK(test::throws_with([&] { exact_body(open); }, "do not close"));
  ExactBodySpec off_face = creased();
  off_face.faces.front().surface.origin = gp_Pnt(0.0, 0.0, -kHeight + 0.01);
  CHECK(test::throws_with([&] { exact_body(off_face); }, "off its face"));
  ExactBodySpec off_vertex = creased();
  off_vertex.vertices.front() = gp_Pnt(kEnd, 0.01, -kHeight);
  CHECK(test::throws_with([&] { exact_body(off_vertex); }, "off its vertex"));
  CHECK(test::throws_with([&] { exact_body(ExactBodySpec{}); }, "no faces"));
}

} // namespace

MITCAD_BUNDLED_TEST(exact_body) {
  test::guarded("cones meet in a sharp crease", test_cones_meet_in_a_sharp_crease);
  test::guarded("what does not fit is refused", test_what_does_not_fit_is_refused);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("exact body: all checks passed\n");
  return 0;
}
