// SPDX-License-Identifier: MIT
// A cut on a body whose far parts hold it together (mitcad#7895). A tee of
// plain cylinders: a run and a branch, a flange with a raised face at each
// of the three ends, a way through each, and a circle of bolt holes in each
// flange. From 64 faces on, a cut takes the holes away from its tool out of
// the body and puts them back afterwards (geometry/src/far_features.hpp).
// The pipe's outside and its bore are bounded by inner wires of the flanges'
// faces, as a bolt hole's wall is, and were taken out too: with 24 holes in
// each flange of the run (67 faces) the first hole of the branch's flange
// left three bodies, two flanges loose; with 20 (59 faces) one.

#include <cmath>
#include <cstdio>
#include <memory>
#include <vector>

#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/cut_away.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/query.hpp"

namespace {

namespace g = mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;

// One end of the tee: its pipe, flange, raised face and bolt holes (mm).
struct End {
  double outer;     // the pipe's outer radius
  double bore;      // its inner radius
  double reach;     // from the centre to the raised face
  double flange;    // the flange's radius
  double thickness; // with the raised face
  double face;      // the raised face's radius
  double raised;    // its height
  double circle;    // the bolt circle's radius
  double hole;      // a bolt hole's radius
  int holes;
};

// An end's direction from the centre and the direction its angles count from.
struct Way {
  gp_Dir along;
  gp_Dir from;
};

// A cylinder about `way` from `start` to `end` along it, its axis moved by
// `off` in the direction at `angle`.
g::Shape cylinder(const Way& way, double radius, double start, double end, double off = 0.0, double angle = 0.0) {
  const gp_Vec along(way.along);
  const gp_Vec x(way.from);
  const gp_Vec y = along.Crossed(x);
  const gp_Vec base = along * start + x * (off * std::cos(angle)) + y * (off * std::sin(angle));
  const gp_Ax2 axes(gp_Pnt(base.XYZ()), way.along, way.from);
  return g::Shape(BRepPrimAPI_MakeCylinder(axes, radius, end - start).Shape());
}

// `body` after the operation, which leaves one valid piece of it.
g::ShapePtr one(g::BooleanOp op, const g::ShapePtr& body, const g::Shape& tool, const char* what) {
  const g::BooleanResult result = g::boolean(op, {body.get()}, tool);
  CHECK(result.touched == std::vector<bool>{true});
  CHECK(result.pieces.size() == 1);
  if (result.pieces.size() != 1) {
    std::fprintf(stderr, "%s: %zu pieces\n", what, result.pieces.size());
  }
  const g::ShapePtr made = result.pieces.at(0).shape;
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  return made;
}

// The first bolt hole of an end, then the others as one tool, as a Circular
// Pattern of it.
g::ShapePtr drilled(g::ShapePtr body, const Way& way, const End& end) {
  const double step = 2.0 * kPi / end.holes;
  const g::Shape first =
      cylinder(way, end.hole, end.reach - end.thickness - 1.0, end.reach + 1.0, end.circle, 0.5 * step);
  body = one(g::BooleanOp::Cut, body, first, "the first bolt hole");
  std::vector<g::Shape> copies;
  for (int k = 1; k < end.holes; ++k) {
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), way.along), step * k);
    copies.emplace_back(BRepBuilderAPI_Transform(first.occt(), turn, true).Shape());
  }
  std::vector<const g::Shape*> raw;
  for (const g::Shape& copy : copies) {
    raw.push_back(&copy);
  }
  return one(g::BooleanOp::Cut, body, *g::unite(raw), "the other bolt holes");
}

// The volume of a cylinder of radius `r` from the axis of one of radius `big`
// across it out to `reach`, without what lies inside that one.
double beside(double r, double big, double reach) {
  constexpr int kSteps = 400;
  double sum = 0.0;
  for (int k = 0; k < kSteps; ++k) {
    const double t = -0.5 * kPi + kPi * (k + 0.5) / kSteps;
    const double y = r * std::sin(t);
    sum += 2.0 * r * r * std::cos(t) * std::cos(t) * (reach - std::sqrt(big * big - y * y));
  }
  return sum * kPi / kSteps;
}

// What an end's flange adds to its pipe, its bolt holes out.
double flange_volume(const End& end) {
  const double plate = end.thickness - end.raised;
  return kPi * (end.flange * end.flange - end.outer * end.outer) * plate + kPi * end.face * end.face * end.raised -
         end.holes * kPi * end.hole * end.hole * plate;
}

void tee(const End& run, const End& branch) {
  const Way ways[] = {{gp_Dir(0.0, 0.0, -1.0), gp_Dir(1.0, 0.0, 0.0)},
                      {gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)},
                      {gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)}};
  const End* const ends[] = {&run, &run, &branch};
  g::ShapePtr body;
  for (int k = 0; k < 3; ++k) {
    const g::Shape arm = cylinder(ways[k], ends[k]->outer, 0.0, ends[k]->reach - ends[k]->raised);
    body = body ? one(g::BooleanOp::Join, body, arm, "an arm") : std::make_shared<g::Shape>(arm);
  }
  for (int k = 0; k < 3; ++k) {
    const End& end = *ends[k];
    // (The raised face starts 1 mm inside the flange.)
    body = one(g::BooleanOp::Join, body, cylinder(ways[k], end.face, end.reach - end.raised - 1.0, end.reach),
               "a raised face");
    body = one(g::BooleanOp::Join, body,
               cylinder(ways[k], end.flange, end.reach - end.thickness, end.reach - end.raised), "a flange");
  }
  for (int k = 0; k < 3; ++k) {
    body = one(g::BooleanOp::Cut, body, cylinder(ways[k], ends[k]->bore, 0.0, ends[k]->reach), "a way through");
    body = drilled(body, ways[k], *ends[k]);
  }
  const double pipes = 2.0 * kPi * run.outer * run.outer * (run.reach - run.raised) +
                       beside(branch.outer, run.outer, branch.reach - branch.raised);
  const double ways_through =
      2.0 * kPi * run.bore * run.bore * run.reach + beside(branch.bore, run.bore, branch.reach);
  const double expected = pipes + 2.0 * flange_volume(run) + flange_volume(branch) - ways_through;
  const double made = g::volume(*body);
  std::printf("tee with %d holes in a flange of the run: %d faces, volume %.3f, expected %.3f\n", run.holes,
              body->face_count(), made, expected);
  // (A bolt hole of the branch's flange is over 5000 mm3.)
  CHECK(std::abs(made - expected) < 1.0e-5 * expected);
  // 19 without the holes: each flange's side, its two plane faces and the
  // raised face's two, and the outside and the way through of both pipes.
  CHECK(body->face_count() == 19 + 2 * run.holes + branch.holes);
}

void test_bolt_holes_of_the_third_flange() {
  const End branch{110.0, 100.0, 500.0, 170.0, 20.0, 130.0, 3.0, 150.0, 10.0, 8};
  tee({350.0, 330.0, 300.0, 430.0, 30.0, 380.0, 5.0, 405.0, 12.0, 24}, branch);
  tee({300.0, 285.0, 500.0, 380.0, 30.0, 330.0, 5.0, 355.0, 12.0, 20}, branch);
}

g::Shape box(double x, double y, double z, double dx, double dy, double dz) {
  return g::Shape(BRepPrimAPI_MakeBox(gp_Pnt(x, y, z), dx, dy, dz).Shape());
}

// Two plates held together by a wall and 60 pillars. The cut takes the wall
// away, 1 mm into both plates: the pillars, far from it, still hold them.
void test_pillars_hold_when_the_wall_goes() {
  std::vector<g::Shape> between{box(5.0, 10.0, 4.0, 5.0, 80.0, 42.0)};
  const Way up{gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)};
  for (int i = 0; i < 10; ++i) {
    for (int j = 0; j < 6; ++j) {
      const double x = 60.0 + 14.0 * i;
      const double y = 12.0 + 15.0 * j;
      between.push_back(cylinder(up, 2.0, 4.0, 46.0, std::hypot(x, y), std::atan2(y, x)));
    }
  }
  std::vector<const g::Shape*> raw;
  for (const g::Shape& shape : between) {
    raw.push_back(&shape);
  }
  const g::Shape bottom = box(0.0, 0.0, 0.0, 200.0, 100.0, 5.0);
  const g::Shape top = box(0.0, 0.0, 45.0, 200.0, 100.0, 5.0);
  const g::BooleanResult joined = g::boolean(g::BooleanOp::Join, {&bottom, &top}, *g::unite(raw));
  CHECK(joined.pieces.size() == 1);
  const g::ShapePtr cut = one(g::BooleanOp::Cut, joined.pieces.at(0).shape, box(4.0, 9.0, 4.0, 7.0, 82.0, 42.0),
                              "the wall's cut");
  const double expected = 2.0 * 200.0 * 100.0 * 5.0 + 60.0 * kPi * 4.0 * 40.0 - 2.0 * 7.0 * 82.0;
  CHECK(std::abs(g::volume(*cut) - expected) < 1.0e-3);
}

// A piece of a cut bar that does not touch the tool shows that the kernel
// took the bar apart elsewhere; the piece beside the tool does not.
void test_a_piece_away_from_the_tool_is_told() {
  const g::Shape bar = box(0.0, 0.0, 0.0, 100.0, 10.0, 10.0);
  const g::Shape tool = box(20.0, -1.0, -1.0, 5.0, 12.0, 12.0);
  CHECK(g::detail::comes_loose(bar, box(90.0, 0.0, 0.0, 10.0, 10.0, 10.0), tool, 1.0e-5));
  CHECK(!g::detail::comes_loose(bar, box(25.0, 0.0, 0.0, 75.0, 10.0, 10.0), tool, 1.0e-5));
}

} // namespace

MITCAD_BUNDLED_TEST(cut_flange_beside_pipe) {
  test::guarded("test_bolt_holes_of_the_third_flange", test_bolt_holes_of_the_third_flange);
  test::guarded("test_pillars_hold_when_the_wall_goes", test_pillars_hold_when_the_wall_goes);
  test::guarded("test_a_piece_away_from_the_tool_is_told", test_a_piece_away_from_the_tool_is_told);
  if (test::failures == 0) {
    std::puts("test_cut_flange_beside_pipe: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
