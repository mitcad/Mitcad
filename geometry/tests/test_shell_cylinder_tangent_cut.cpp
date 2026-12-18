// SPDX-License-Identifier: MIT
// Shell of a cylinder with a cut whose arc is tangent to the cylinder's side
// and to the cut's line (mitcad#5467, GitHub mitcad/Mitcad#1750: "never
// stops spinning"). The reported design did not come with the report; the
// body is rebuilt from its steps: a circle extruded, then on the top a
// sketch with an arc and a line, the arc constrained tangent at both ends,
// cut with Extrude, then Shell with its defaults (Inside 2 mm, Tangent
// Chain on).
//
// The body, made with MitCad's Extrude and Cut: a cylinder of radius 20 and
// 30 high about Z, its circle's seam at `seam` radians from X. The cut's
// region on the top, bounded as the sketch on the top bounds it by the
// face's projected outline: the line x = 10 (the flat), an arc of radius
// `blend` tangent to the line and inside the circle (the body's corner
// between the flat and the side, rounded), and the circle between them
// through +X. The parts:
//   through        blend 5, cut through the whole height;
//   step           blend 5, cut from the top down to z = 15 (a step);
//   small_blend    blend 1.5, under the wall, through the whole height;
//   step_on_seam   as step, the circle's seam on the line where the arc
//                  meets the side (the arc's face meets the side along the
//                  seam's line above the step: the seam moved off that edge
//                  first, mitcad#4417, then the body as it is, then the seam
//                  moved off near edges, mitcad#4662).
// Each body is shelled 2 mm inside: the top removed, Sharp and Rounded; the
// flat removed with Tangent Chain (which carries the removal over the arc's
// face onto the whole side), Sharp and Rounded; the flat alone removed,
// Sharp. Each shell ends within 30 s (times MITCAD_TEST_TIME_SCALE), with
// either a valid wall (hollow at (-5, 0, 15), solid in the bottom wall at
// (-5, 0, 1), and where the side is kept, solid in the side's wall at
// (-19, 0, 15)) or an error in words (no names of the geometry kernel's
// classes). The ctest runs with MITCAD_SHELL_TRACE, so that a slow step
// shows in its output with its time.

#include <chrono>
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
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "test_time_scale.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 20.0;
constexpr double kHeight = 30.0;
constexpr double kFlat = 10.0;
constexpr double kWall = 2.0;
constexpr double kWithin = 30.0; // s

struct Part {
  const char* name;
  double blend;
  // The cut's lower end (its upper end is above the top).
  double floor;
  // Where the cylinder's circle has its seam, in radians from X; negative:
  // on the line where the blend's arc meets the circle.
  double seam;
};

const Part kParts[] = {
    {"through", 5.0, -1.0, 0.0},
    {"step", 5.0, 15.0, 0.0},
    {"small_blend", 1.5, -1.0, 0.0},
    {"step_on_seam", 5.0, 15.0, -1.0},
};

// The angle (from X, about the circle's centre) of the point where the
// blend's arc meets the circle, and the blend's centre.
double tangent_angle(double blend, gp_Pnt2d& centre) {
  const double cy = std::sqrt((kRadius - blend) * (kRadius - blend) - (kFlat - blend) * (kFlat - blend));
  centre = gp_Pnt2d(kFlat - blend, cy);
  return std::atan2(cy, kFlat - blend);
}

ShapePtr prism_z(const std::string& feature, const Region& region, double start, double end) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = {region};
  spec.start = start;
  spec.end = end;
  return extrude(spec);
}

// The cylinder less the cut; null (and a failed check) where it cannot be made.
ShapePtr body_of(const Part& part) {
  gp_Pnt2d centre;
  const double touch = tangent_angle(part.blend, centre);
  Segment circle;
  circle.name = "c1";
  circle.kind = SegmentKind::Circle;
  circle.center = gp_Pnt2d(0.0, 0.0);
  circle.radius = kRadius;
  circle.rotation = part.seam < 0.0 ? touch : part.seam;
  Region disc;
  disc.name = "r{c1}";
  disc.loops.push_back(Loop{{circle}});
  const ShapePtr cylinder = prism_z("F1", disc, 0.0, kHeight);
  // The cut's region: the flat from the blend down to the circle, the circle
  // from there through +X to the blend, the blend back to the flat.
  const double below = std::acos(kFlat / kRadius);
  Segment flat;
  flat.name = "c3";
  flat.kind = SegmentKind::Line;
  flat.start = gp_Pnt2d(kFlat, centre.Y());
  flat.end = gp_Pnt2d(kFlat, -kRadius * std::sin(below));
  Segment rim;
  rim.name = "c2";
  rim.kind = SegmentKind::Arc;
  rim.center = gp_Pnt2d(0.0, 0.0);
  rim.radius = kRadius;
  rim.start_angle = -below;
  rim.end_angle = touch;
  Segment arc;
  arc.name = "c4";
  arc.kind = SegmentKind::Arc;
  arc.center = centre;
  arc.radius = part.blend;
  arc.start_angle = 0.0;
  arc.end_angle = touch;
  Region cut_region;
  cut_region.name = "r{c3,c2,c4}";
  cut_region.loops.push_back(Loop{{flat, rim, arc}});
  const ShapePtr tool = prism_z("F3", cut_region, part.floor, kHeight + 1.0);
  const BooleanResult cut = boolean(BooleanOp::Cut, {cylinder.get()}, *tool);
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return nullptr;
  }
  const ShapePtr body = cut.pieces.front().shape;
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  return body;
}

// The face of the body on the plane through `point` with the normal along
// `axis` (0 X, 2 Z); -1 where there is none.
int plane_face(const Shape& body, const gp_Pnt& point, int axis) {
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(TopoDS::Face(body.face(f)));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    const double along = axis == 0 ? plane.Axis().Direction().X() : plane.Axis().Direction().Z();
    if (std::abs(std::abs(along) - 1.0) < 1e-9 && plane.Distance(point) < 1e-6) {
      return f;
    }
  }
  return -1;
}

bool inside(const TopoDS_Shape& shape, const gp_Pnt& point) {
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    BRepClass3d_SolidClassifier classifier(it.Current(), point, 1e-7);
    if (classifier.State() == TopAbs_IN) {
      return true;
    }
  }
  return false;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// Words of the geometry kernel's own that a message a person reads must not
// carry.
bool in_words(const std::string& message) {
  if (message.empty()) {
    return false;
  }
  for (const char* word : {"Standard_", "StdFail", "BRep", "NCollection", "TopoDS", "Geom_", "::"}) {
    if (message.find(word) != std::string::npos) {
      return false;
    }
  }
  return true;
}

void shell_case(const Part& part, const Shape& body, const char* what, int removed, bool rounded, bool chain,
                bool side_kept) {
  ShellSpec spec;
  spec.faces = {body.face_names(removed).front()};
  spec.inside = kWall;
  spec.rounded = rounded;
  spec.tangent_chain = chain;
  const auto start = std::chrono::steady_clock::now();
  ShapePtr wall;
  std::string refusal;
  try {
    wall = shell("F4", body, spec);
  } catch (const std::exception& error) {
    refusal = error.what();
  }
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  const std::string said = error_message(refusal);
  std::printf("%s, %s: %s after %.1f s\n", part.name, what, wall ? "built" : said.c_str(), seconds);
  std::fflush(stdout);
  CHECK(mitcad::test_time::within(seconds, kWithin, std::string(part.name) + ", " + what));
  if (!wall) {
    CHECK(in_words(said));
    return;
  }
  const TopoDS_Shape& made = wall->occt();
  CHECK(BRepCheck_Analyzer(made).IsValid());
  const double volume = volume_of(made);
  CHECK(volume > 0.0 && volume < volume_of(body.occt()));
  CHECK(!inside(made, gp_Pnt(-5.0, 0.0, 15.0)));
  CHECK(inside(made, gp_Pnt(-5.0, 0.0, 0.5 * kWall)));
  if (side_kept) {
    CHECK(inside(made, gp_Pnt(-kRadius + 0.5 * kWall, 0.0, 15.0)));
  }
}

void run(const Part& part) {
  std::printf("part %s\n", part.name);
  std::fflush(stdout);
  const ShapePtr body = body_of(part);
  if (!body) {
    return;
  }
  const int top = plane_face(*body, gp_Pnt(0.0, 0.0, kHeight), 2);
  const int flat = plane_face(*body, gp_Pnt(kFlat, 0.0, kHeight - 1.0), 0);
  CHECK(top >= 0);
  CHECK(flat >= 0);
  if (top < 0 || flat < 0) {
    return;
  }
  shell_case(part, *body, "the top removed, Sharp", top, false, true, true);
  shell_case(part, *body, "the top removed, Rounded", top, true, true, true);
  shell_case(part, *body, "the flat removed with Tangent Chain, Sharp", flat, false, true, false);
  shell_case(part, *body, "the flat removed with Tangent Chain, Rounded", flat, true, true, false);
  shell_case(part, *body, "the flat alone removed, Sharp", flat, false, false, true);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(shell_cylinder_tangent_cut) {
  const std::vector<std::string> args(argv + 1, argv + argc);
  bool known = args.empty();
  for (const test::Part& part : test::kParts) {
    known = known || (args.size() == 1 && args[0] == part.name);
  }
  if (!known) {
    std::fprintf(stderr, "usage: test_shell_cylinder_tangent_cut [through | step | small_blend | step_on_seam]\n");
    return 2;
  }
  for (const test::Part& part : test::kParts) {
    if (args.empty() || args[0] == part.name) {
      test::guarded(part.name, [&] { test::run(part); });
    }
  }
  if (test::failures == 0) {
    std::puts("test_shell_cylinder_tangent_cut: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
