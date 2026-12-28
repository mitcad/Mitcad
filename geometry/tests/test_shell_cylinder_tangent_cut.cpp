// SPDX-License-Identifier: MIT
// Shell of a cylinder with a cut whose arc is tangent to the cylinder's side
// and to the cut's line (mitcad#5467, GitHub mitcad/Mitcad#1750: "never
// stops spinning"). The first four parts rebuild the body from the
// report's steps, before its design came: a circle extruded, then on the
// top a sketch with an arc and a line, the arc constrained tangent at both
// ends, cut with Extrude, then Shell with its defaults (Inside 2 mm,
// Tangent Chain on). The fifth, `reported`, is the reporter's own body
// (below), rebuilt from its design's numbers so that it runs without the
// design.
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
// (-5, 0, 1), where the side is kept, solid in the side's wall at
// (-19, 0, 15), and open at the removed face) or, in the settings no wall is
// built for yet (Today::Open below), an error in words (no names of the
// geometry kernel's classes). The ctest runs with MITCAD_SHELL_TRACE, so
// that a slow step shows in its output with its time (and a step that never
// ends by its line `step <what>: begins` with no end after it).
//
// The reporter's body (`reported`; its design is in github-1750/ under
// MITCAD_MITCAD_REPORTED): a cup, a cylinder of radius 65.863 and 109 high
// about Z with a pocket of radius 34.613 cut 74 deep from its top (a floor
// at z = 35), and a V-shaped notch cut through the cup's wall on the -Y
// side from z = 42 up through the top: its sketch on the XZ plane (u along
// X, v up), an arc of radius 5.9 at the bottom tangent at both ends to two
// arcs of radius 306 and 452 that widen the notch upwards, closed by a line
// above the top, extruded 144.5 along -Y. Its numbers are the design's.
// Shelled 2 mm inside: the top removed, Sharp and Rounded; the notch's
// round removed with Tangent Chain (which carries the removal over its two
// sides), Sharp and Rounded; the round alone removed, Sharp; closed (no face
// removed), Sharp and Rounded; the pocket's floor removed, Sharp; the
// bottom removed, Sharp. Each ends within 30 s (the Sharp walls that keep
// the notch's sides took 22 to 82 s before OCCT port patch 5467) with a
// valid wall (hollow in the cup's wall at (50, 0, 60) and under the floor at
// (20, 0, 20); solid in the outer side's and the pocket side's walls, and in
// the top's, the floor's and the bottom's where they are kept; open at the
// removed face). The Sharp walls that keep the notch's sides were refused
// before OCCT port patch 6287 (mitcad#6287) and are held to their volume,
// integrated from the body's numbers. Only the notch's round removed with
// Tangent Chain, Rounded, may still end in an error in words instead.

#include <chrono>
#include <cmath>
#include <cstdio>
#include <exception>
#include <optional>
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

// The volume integrated to a relative error of 1e-9, for a comparison with an
// exact one. volume_of's fixed number of points is not enough for that: the
// reported cup's wall with the notch's round alone removed measures 0.42 mm3
// (2.4e-6 of it) too much with it.
double exact_volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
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

// Whether a setting's wall is built today: one that is and comes back
// refused fails the test; where none is built yet, a wall or a refusal in
// words passes.
enum class Today { Built, Open };

// `opening`: a point in the removed face's wall, were it kept: not solid.
void shell_case(const Part& part, const Shape& body, const char* what, int removed, bool rounded, bool chain,
                bool side_kept, const gp_Pnt& opening, Today today) {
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
    CHECK(today == Today::Open);
    CHECK(in_words(said));
    return;
  }
  const TopoDS_Shape& made = wall->occt();
  CHECK(BRepCheck_Analyzer(made).IsValid());
  const double volume = volume_of(made);
  CHECK(volume > 0.0 && volume < volume_of(body.occt()));
  CHECK(!inside(made, gp_Pnt(-5.0, 0.0, 15.0)));
  CHECK(!inside(made, opening));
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
  const gp_Pnt under_top(-5.0, 0.0, kHeight - 0.5 * kWall);
  const gp_Pnt behind_flat(kFlat - 0.5 * kWall, 0.0, 22.0);
  const Today chain_sharp = part.floor < 0.0 ? Today::Built : Today::Open;
  shell_case(part, *body, "the top removed, Sharp", top, false, true, true, under_top, Today::Built);
  shell_case(part, *body, "the top removed, Rounded", top, true, true, true, under_top, Today::Built);
  shell_case(part, *body, "the flat removed with Tangent Chain, Sharp", flat, false, true, false, behind_flat,
             chain_sharp);
  shell_case(part, *body, "the flat removed with Tangent Chain, Rounded", flat, true, true, false, behind_flat,
             Today::Open);
  shell_case(part, *body, "the flat alone removed, Sharp", flat, false, false, true, behind_flat, Today::Open);
}

// The reporter's body (see the top): the design's numbers.
constexpr double kCupRadius = 65.86334305523283;
constexpr double kCupHeight = 109.0;
constexpr double kPocketRadius = 34.61287612194491;
constexpr double kPocketDepth = 74.0;
constexpr double kNotchLength = 144.5;
// The notch's sketch points (u along X, v along Z): the round's ends and
// centre, the sides' far ends and centres.
const gp_Pnt2d kRoundStart(-4.921413476986763, 46.64788018289952);
const gp_Pnt2d kRoundEnd(6.532365839512395, 46.4139975200059);
const gp_Pnt2d kRoundCentre(0.8355984005590006, 48.00609416255254);
const gp_Pnt2d kRightEnd(17.703354401727125, 119.68371073189039);
const gp_Pnt2d kRightCentre(-288.61378876894446, 128.89958374906325);
const gp_Pnt2d kLeftEnd(-15.855313250416385, 118.37717989710578);
const gp_Pnt2d kLeftCentre(434.6249648982553, 150.3471687224282);

// The arc about `centre` counter-clockwise from `from` to `to`.
Segment arc_of(const char* name, const gp_Pnt2d& centre, const gp_Pnt2d& from, const gp_Pnt2d& to) {
  Segment arc;
  arc.name = name;
  arc.kind = SegmentKind::Arc;
  arc.center = centre;
  arc.radius = centre.Distance(from);
  arc.start_angle = std::atan2(from.Y() - centre.Y(), from.X() - centre.X());
  arc.end_angle = std::atan2(to.Y() - centre.Y(), to.X() - centre.X());
  return arc;
}

Region disc_of(const char* region, const char* name, double radius) {
  Segment circle;
  circle.name = name;
  circle.kind = SegmentKind::Circle;
  circle.center = gp_Pnt2d(0.0, 0.0);
  circle.radius = radius;
  Region disc;
  disc.name = region;
  disc.loops.push_back(Loop{{circle}});
  return disc;
}

// The cup with its notch, as the design's three extrusions make it; null
// (and a failed check) where it cannot be made.
ShapePtr reported_body() {
  const ShapePtr cylinder = prism_z("F2", disc_of("r{c2}", "c2", kCupRadius), 0.0, kCupHeight);
  const ShapePtr pocket =
      prism_z("F4", disc_of("r{c3}", "c3", kPocketRadius), kCupHeight - kPocketDepth, kCupHeight);
  const BooleanResult cup = boolean(BooleanOp::Cut, {cylinder.get()}, *pocket);
  CHECK(cup.pieces.size() == 1);
  if (cup.pieces.size() != 1) {
    return nullptr;
  }
  Segment line;
  line.name = "c11[c8,c5]";
  line.kind = SegmentKind::Line;
  line.start = kLeftEnd;
  line.end = kRightEnd;
  Region notch;
  notch.name = "r{c1[c8,c5],c5[c1,c11],c8[c11,c1],c11[c8,c5]}";
  notch.loops.push_back(Loop{{arc_of("c1[c8,c5]", kRoundCentre, kRoundStart, kRoundEnd),
                              arc_of("c5[c1,c11]", kRightCentre, kRoundEnd, kRightEnd), line,
                              arc_of("c8[c11,c1]", kLeftCentre, kLeftEnd, kRoundStart)}});
  ExtrudeSpec spec;
  spec.feature = "F6";
  spec.frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.direction = spec.frame.normal();
  spec.regions = {notch};
  spec.start = 0.0;
  spec.end = kNotchLength;
  const ShapePtr tool = extrude(spec);
  const BooleanResult cut = boolean(BooleanOp::Cut, {cup.pieces.front().shape.get()}, *tool);
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return nullptr;
  }
  const ShapePtr body = cut.pieces.front().shape;
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  return body;
}

// The body's face on a cylinder of `radius`; -1 where there is none.
int cylinder_face(const Shape& body, double radius) {
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(TopoDS::Face(body.face(f)));
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - radius) < 1e-6) {
      return f;
    }
  }
  return -1;
}

// (mitcad#5467) Every Sharp wall that keeps the notch's sides took 42 to
// 82 s in the bundle checks before OCCT port patch 5467 (allowed 240 s
// then): the geometry kernel's offset with sharp joins took 13 to 39 s on
// this 8-face body, the corners of the notch's wall with the cup's sides
// not found on the pieces of its sections, and gave a wall closed over the
// opening, and the cavity's inward offset as long again. With the patch
// the kernel's offset ends within a second there (not done), and each case
// is held to kWithin like the others.

// The Sharp walls' volumes, integrated from the body's numbers without the
// geometry kernel: the body less its cavity, 2 mm inside every kept face and
// up to the removed one's surface (the round's opening ends square to the
// wall along its two tangent lines).
constexpr double kTopWall = 158057.637;
constexpr double kClosedWall = 173241.500;
constexpr double kFloorWall = 164818.873;
constexpr double kRoundWall = 172243.125;
constexpr double kBottomWall = 147615.362;

// What a shell of the reporter's body must come to: a wall of any volume, a
// wall of a given volume (within a millionth of it), or either a wall or a
// refusal in words.
constexpr double kAnyWall = 0.0;
constexpr double kMayRefuse = -1.0;

// One shell of the reporter's body (see the top): `removed` the faces
// picked (none: closed); `opening` a point in the removed face's wall, were
// it kept: not solid; `expected` the wall's volume, kAnyWall or kMayRefuse;
// `top_kept`, `floor_kept` and `bottom_kept` whether those faces are kept.
void reported_case(const Shape& body, const char* what, const std::vector<int>& removed, bool rounded, bool chain,
                   const std::optional<gp_Pnt>& opening, double expected, bool top_kept, bool floor_kept,
                   bool bottom_kept = true) {
  ShellSpec spec;
  for (const int f : removed) {
    spec.faces.push_back(body.face_names(f).front());
  }
  spec.inside = kWall;
  spec.rounded = rounded;
  spec.tangent_chain = chain;
  const auto start = std::chrono::steady_clock::now();
  ShapePtr wall;
  std::string refusal;
  try {
    wall = shell("F7", body, spec);
  } catch (const std::exception& error) {
    refusal = error.what();
  }
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  const std::string said = error_message(refusal);
  std::printf("reported, %s: %s after %.1f s\n", what, wall ? "built" : said.c_str(), seconds);
  std::fflush(stdout);
  CHECK(mitcad::test_time::within(seconds, kWithin, std::string("reported, ") + what));
  if (!wall) {
    CHECK(in_words(said));
    CHECK(expected == kMayRefuse);
    return;
  }
  const TopoDS_Shape& made = wall->occt();
  CHECK(BRepCheck_Analyzer(made).IsValid());
  const double volume = volume_of(made);
  CHECK(volume > 0.0 && volume < volume_of(body.occt()));
  std::printf("reported, %s: volume %.3f\n", what, volume);
  if (expected > 0.0) {
    const double exact = exact_volume_of(made);
    std::printf("reported, %s: volume to 1e-9 %.6f, expected %.3f\n", what, exact, expected);
    CHECK(std::abs(exact - expected) < 1e-6 * expected);
  }
  // Hollow in the cup's wall and under the floor.
  CHECK(!inside(made, gp_Pnt(50.0, 0.0, 60.0)));
  CHECK(!inside(made, gp_Pnt(20.0, 0.0, 20.0)));
  if (opening) {
    CHECK(!inside(made, *opening));
  }
  // Solid in the outer side's and the pocket side's walls, and in the bottom's where it is kept.
  if (bottom_kept) {
    CHECK(inside(made, gp_Pnt(50.0, 0.0, 0.5 * kWall)));
  }
  CHECK(inside(made, gp_Pnt(kCupRadius - 0.5 * kWall, 0.0, 60.0)));
  CHECK(inside(made, gp_Pnt(kPocketRadius + 0.5 * kWall, 0.0, 60.0)));
  if (top_kept) {
    CHECK(inside(made, gp_Pnt(50.0, 0.0, kCupHeight - 0.5 * kWall)));
  }
  if (floor_kept) {
    CHECK(inside(made, gp_Pnt(20.0, 0.0, kCupHeight - kPocketDepth - 0.5 * kWall)));
  }
}

void run_reported() {
  std::printf("part reported\n");
  std::fflush(stdout);
  const ShapePtr body = reported_body();
  if (!body) {
    return;
  }
  const int top = plane_face(*body, gp_Pnt(50.0, 0.0, kCupHeight), 2);
  const int pocket_floor = plane_face(*body, gp_Pnt(20.0, 0.0, kCupHeight - kPocketDepth), 2);
  const int bottom = plane_face(*body, gp_Pnt(50.0, 0.0, 0.0), 2);
  const int notch_round = cylinder_face(*body, kRoundCentre.Distance(kRoundStart));
  CHECK(top >= 0);
  CHECK(pocket_floor >= 0);
  CHECK(bottom >= 0);
  CHECK(notch_round >= 0);
  if (top < 0 || pocket_floor < 0 || bottom < 0 || notch_round < 0) {
    return;
  }
  const gp_Pnt under_top(50.0, 0.0, kCupHeight - 0.5 * kWall);
  const gp_Pnt under_round(kRoundCentre.X(), -50.0,
                           kRoundCentre.Y() - kRoundCentre.Distance(kRoundStart) - 0.5 * kWall);
  const gp_Pnt under_floor(20.0, 0.0, kCupHeight - kPocketDepth - 0.5 * kWall);
  const gp_Pnt over_bottom(50.0, 0.0, 0.5 * kWall);
  reported_case(*body, "the top removed, Sharp", {top}, false, true, under_top, kTopWall, false, true);
  reported_case(*body, "the top removed, Rounded", {top}, true, true, under_top, kAnyWall, false, true);
  reported_case(*body, "the notch's round removed with Tangent Chain, Sharp", {notch_round}, false, true, under_round,
                kAnyWall, true, true);
  reported_case(*body, "the notch's round removed with Tangent Chain, Rounded", {notch_round}, true, true,
                under_round, kMayRefuse, true, true);
  reported_case(*body, "the notch's round alone removed, Sharp", {notch_round}, false, false, under_round, kRoundWall,
                true, true);
  reported_case(*body, "closed, Sharp", {}, false, true, std::nullopt, kClosedWall, true, true);
  reported_case(*body, "closed, Rounded", {}, true, true, std::nullopt, kAnyWall, true, true);
  reported_case(*body, "the floor removed, Sharp", {pocket_floor}, false, true, under_floor, kFloorWall, true, false);
  reported_case(*body, "the bottom removed, Sharp", {bottom}, false, true, over_bottom, kBottomWall, true, true, false);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(shell_cylinder_tangent_cut) {
  const std::vector<std::string> args(argv + 1, argv + argc);
  bool known = args.empty() || (args.size() == 1 && args[0] == "reported");
  for (const test::Part& part : test::kParts) {
    known = known || (args.size() == 1 && args[0] == part.name);
  }
  if (!known) {
    std::fprintf(stderr,
                 "usage: test_shell_cylinder_tangent_cut [through | step | small_blend | step_on_seam | reported]\n");
    return 2;
  }
  for (const test::Part& part : test::kParts) {
    if (args.empty() || args[0] == part.name) {
      test::guarded(part.name, [&] { test::run(part); });
    }
  }
  if (args.empty() || args[0] == "reported") {
    test::guarded("reported", [] { test::run_reported(); });
  }
  if (test::failures == 0) {
    std::puts("test_shell_cylinder_tangent_cut: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
