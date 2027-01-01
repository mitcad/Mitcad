// SPDX-License-Identifier: MIT
// Sweeps, lofts, pipes, coils, ribs and webs (F3): the volumes of the T0
// models (sweep_*, loft_*, pipe_*, ui_coil, ui_rib) and analytic ones,
// names, and failures.

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <map>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <Bnd_Box.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Line.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_Map.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>

#include "../src/util.hpp"
#include "check.hpp"
#include "crash_frames.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/rib.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The analysis library's integrals (query.hpp), exact enough for B-spline
// faces, also for faces that run many turns: OCCT's adaptive integration
// gave a nut threaded with such faces (a thread built as a B-rep,
// mitcad#235) 0.056 mm³ too much of its 269.28 mm³, and 1.40 too little
// with 18 turns.
double precise_volume(const Shape& shape) { return mitcad::geometry::volume(shape); }

ModelCurve line3(const gp_Pnt& a, const gp_Pnt& b) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Line;
  curve.start = a;
  curve.end = b;
  return curve;
}

ModelCurve arc3(const gp_Pnt& center, const gp_Dir& normal, const gp_Dir& x, double radius, double first,
                double last) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Conic;
  curve.center = center;
  curve.normal = normal;
  curve.x_axis = x;
  curve.major = curve.minor = radius;
  curve.first = first;
  curve.last = last;
  curve.closed = last - first >= 2 * kPi - 1e-12;
  return curve;
}

// The path of sweep_path and pipe_path: (0,0)-(40,0), a quarter of radius 20
// about (40, 20) to (60, 20), then up to (60, 60); 80 + 10 pi long.
Path bent_path() {
  return {{"c1", line3(gp_Pnt(0, 0, 0), gp_Pnt(40, 0, 0))},
          {"c2", arc3(gp_Pnt(40, 20, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), 20, -kPi / 2, 0)},
          {"c3", line3(gp_Pnt(60, 20, 0), gp_Pnt(60, 60, 0))}};
}

Path line_path(double x0, double x1) { return {{"c1", line3(gp_Pnt(x0, 0, 0), gp_Pnt(x1, 0, 0))}}; }

// The YZ origin plane's sketch frame (x = -Z, y = +Y, normal +X).
Frame yz() {
  Frame frame;
  frame.x_axis = gp_Dir(0, 0, -1);
  frame.y_axis = gp_Dir(0, 1, 0);
  return frame;
}

SweepSpec circle_sweep(Path path, double radius) {
  SweepSpec spec;
  spec.feature = "F5";
  spec.frame = yz();
  spec.regions = {circle(1, 0, 0, radius)};
  spec.path = std::move(path);
  return spec;
}

double face_min_x(const Shape& shape, const std::string& name) {
  const std::vector<int> faces = shape.find_faces(name);
  return faces.size() == 1 ? bounding_box(Shape(shape.face(faces.front()))).min.X() : -1e9;
}

// (mitcad#4681) How far along the path the sweep's refusal of a narrowing
// Taper Angle says it closes the profile; -1 where it is built or refused
// otherwise (the message printed).
double taper_closing_at(const SweepSpec& spec) {
  const std::string lead = "the narrowing Taper Angle closes the profile, or a part of it, ";
  const std::string tail = " mm along the path from it, before the end of the sweep; make the Taper Angle closer "
                           "to zero or the path shorter";
  try {
    sweep(spec);
  } catch (const std::exception& error) {
    const std::string text = error.what();
    const std::size_t at = text.find(lead);
    if (at != std::string::npos && text.find(tail) != std::string::npos) {
      return std::stod(text.substr(at + lead.size()));
    }
    std::fprintf(stderr, "unexpected error: %s\n", text.c_str());
    return -1.0;
  }
  std::fprintf(stderr, "no error, expected the taper to close the profile\n");
  return -1.0;
}

void test_sweeps() {
  // sweep_path: V = pi r^2 L (Pappus).
  const ShapePtr bent = sweep(circle_sweep(bent_path(), 5));
  CHECK_NEAR_TOL(precise_volume(*bent), kPi * 25 * (80 + 10 * kPi), 1e-6);
  CHECK(faces_named(*bent, "F5:start(r{c1})") == 1 && faces_named(*bent, "F5:end(r{c1})") == 1);
  CHECK(!bent->find_faces("F5:side(c1)").empty());
  CHECK(near(bounding_box(Shape(bent->face(bent->find_faces("F5:start(r{c1})").front()))).max.X(), 0, 1e-9));
  CHECK(edge_names_unique(*bent));

  // The profile inside the path: both ways; start ends side one.
  SweepSpec middle = circle_sweep(line_path(-20, 30), 5);
  const ShapePtr both = sweep(middle);
  CHECK_NEAR_TOL(precise_volume(*both), kPi * 25 * 50, 1e-6);
  CHECK(near(face_min_x(*both, "F5:start(r{c1})"), 30, 1e-9));
  CHECK(near(face_min_x(*both, "F5:end(r{c1})"), -20, 1e-9));
  // Halves of each side: from -10 to 15.
  middle.extent1 = 0.5;
  middle.extent2 = 0.5;
  const ShapePtr halves = sweep(middle);
  CHECK_NEAR_TOL(precise_volume(*halves), kPi * 25 * 25, 1e-6);
  CHECK(near(bounding_box(*halves).min.X(), -10, 1e-6) && near(bounding_box(*halves).max.X(), 15, 1e-6));
  // Half of the bent path, from its start.
  SweepSpec half = circle_sweep(bent_path(), 5);
  half.extent1 = 0.5;
  CHECK_NEAR_TOL(precise_volume(*sweep(half)), kPi * 25 * (80 + 10 * kPi) / 2, 1e-6);

  // sweep_twist: a 10 mm square turned 90 degrees over 50 mm keeps its area.
  SweepSpec twist;
  twist.feature = "F5";
  twist.frame = yz();
  twist.regions = {rectangle(1, -5, -5, 10, 10)};
  twist.path = line_path(0, 50);
  twist.twist = kPi / 2;
  const ShapePtr twisted = sweep(twist);
  CHECK_NEAR_TOL(precise_volume(*twisted), 10 * 10 * 50, 1e-5);
  // Halfway it is turned 45 degrees and stands on a corner, 5 sqrt 2 up
  // (without the twist, which keeps the volume and the end cap, 5).
  CHECK(near(bounding_box(*twisted).max.Y(), 5 * std::sqrt(2.0), 1e-3));
  CHECK(faces_named(*twisted, side("F5", 1, 0)) == 1 && faces_named(*twisted, end_cap("F5", 1)) == 1);
  CHECK(edge_names_unique(*twisted));

  // sweep_guide_rail: the rail from (0, 5) to (50, 10) scales the circle
  // into a frustum.
  SweepSpec rail = circle_sweep(line_path(0, 50), 5);
  rail.rail = {{"c2", line3(gp_Pnt(0, 5, 0), gp_Pnt(50, 10, 0))}};
  CHECK_NEAR_TOL(precise_volume(*sweep(rail)), kPi * 50 / 3 * (25 + 50 + 100), 1e-5);
  // Only towards the rail: an elliptic frustum, a = 5..10, b = 5.
  rail.scaling = ProfileScaling::Stretch;
  CHECK_NEAR_TOL(precise_volume(*sweep(rail)), kPi * 5 * 50 * (5 + 10) / 2, 1e-5);
  rail.scaling = ProfileScaling::None;
  CHECK_NEAR_TOL(precise_volume(*sweep(rail)), kPi * 25 * 50, 1e-5);

  // A taper: the circle grows by tan(taper) per unit of length, the same
  // frustum.
  SweepSpec taper = circle_sweep(line_path(0, 50), 5);
  taper.taper = std::atan(0.1);
  CHECK_NEAR_TOL(precise_volume(*sweep(taper)), kPi * 50 / 3 * (25 + 50 + 100), 1e-5);
  // Along the bend the area grows the same way: V = pi int (5 + s/10)^2 ds.
  SweepSpec bent_taper = circle_sweep(bent_path(), 5);
  bent_taper.taper = std::atan(0.1);
  const double length = 80 + 10 * kPi;
  const double r1 = 5 + length / 10;
  CHECK_NEAR_TOL(precise_volume(*sweep(bent_taper)), kPi * 10.0 / 3.0 * (r1 * r1 * r1 - 125), 1e-4);
  bent_taper.taper = -std::atan(0.1);
  // (mitcad#4681) In words, with where: 5 / 0.1 mm along the path.
  CHECK(near(taper_closing_at(bent_taper), 50.0, 1e-3));
  // Each side of a square leans out by the angle (the outline is offset, not
  // scaled): 5 degrees over 50 mm make the side 10 + 2 * 50 tan 5.
  SweepSpec lean = twist;
  lean.twist = 0;
  lean.taper = kPi / 36;
  const double end_side = 10 + 100 * std::tan(kPi / 36);
  CHECK_NEAR_TOL(precise_volume(*sweep(lean)), 50.0 / 3 * (100 + 10 * end_side + end_side * end_side), 1e-6);
  CHECK(faces_named(*sweep(lean), side("F5", 1, 0)) == 1);

  // Parallel along 60 degrees of a circle: the profile keeps facing +X, so
  // every slice across X is the circle: V = A * 50 sin 60.
  SweepSpec parallel = circle_sweep(
      {{"c1", arc3(gp_Pnt(0, 50, 0), gp_Dir(0, 0, 1), gp_Dir(0, -1, 0), 50, 0, kPi / 3)}}, 2);
  CHECK_NEAR_TOL(precise_volume(*sweep(parallel)), kPi * 4 * 50 * kPi / 3, 1e-6);
  parallel.orientation = SweepOrientation::Parallel;
  CHECK_NEAR_TOL(precise_volume(*sweep(parallel)), kPi * 4 * 50 * std::sqrt(3.0) / 2, 1e-5);
  parallel.twist = 1.0;
  CHECK(throws_with([&] { sweep(parallel); }, "unsupported: twists"));

  // A ring profile keeps its hole; round a closed path there are no caps.
  SweepSpec ring = circle_sweep(
      {{"c4", arc3(gp_Pnt(0, 30, 0), gp_Dir(0, 0, 1), gp_Dir(0, -1, 0), 30, 0, 2 * kPi)}}, 5);
  Region annulus = circle(1, 0, 0, 5);
  annulus.loops.push_back(circle(2, 0, 0, 3).loops.front());
  annulus.name = "r{c1}";
  ring.regions = {annulus};
  ring.extent2 = 0;
  const ShapePtr torus = sweep(ring);
  CHECK_NEAR_TOL(precise_volume(*torus), kPi * (25 - 9) * 2 * kPi * 30, 1e-6);
  CHECK(torus->find_faces("F5:start(r{c1})").empty());
  CHECK(!torus->find_faces("F5:side(c2)").empty());
  ring.extent1 = 0.25;
  CHECK_NEAR_TOL(precise_volume(*sweep(ring)), kPi * 16 * 2 * kPi * 30 / 4, 1e-6);

  // Paths that do not join.
  SweepSpec gap = circle_sweep(bent_path(), 5);
  gap.path[2].curve.start = gp_Pnt(70, 20, 0);
  CHECK(throws_with([&] { sweep(gap); }, "path curve c3 does not join"));
}

// A path whose first line meets its arc at a slight kink (0.7 degrees, as
// sketches drawn without a tangent constraint have): (0,0)-(10,0), a quarter
// of radius 5 less the kink, then 20 up along +Y; and its length.
Path kinked_path(double& length) {
  const double kink = 0.012;
  const gp_Pnt center(10 - 5 * std::sin(kink), 5 * std::cos(kink), 0);
  const gp_Pnt top(center.X() + 5, center.Y(), 0);
  length = 10 + 5 * (kPi / 2 - kink) + 20;
  return {{"c1", line3(gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0))},
          {"c2", arc3(center, gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), 5, kink - kPi / 2, 0)},
          {"c3", line3(top, gp_Pnt(top.X(), top.Y() + 20, 0))}};
}

// A sketch frame in the plane y = `y` (normal +Y) with its origin at x.
Frame xz_at(double x, double y) {
  Frame frame;
  frame.origin = gp_Pnt(x, y, 0);
  frame.x_axis = gp_Dir(1, 0, 0);
  frame.y_axis = gp_Dir(0, 0, -1);
  return frame;
}

bool valid(const Shape& shape) { return BRepCheck_Analyzer(shape.occt()).IsValid(); }

// Sweeps with the profile at an end of the path, swept backwards (only the
// part before the profile), as cuts and joins.
void test_backward_sweeps() {
  // The bent path's end is (60, 60), where its last line runs along +Y.
  SweepSpec back = circle_sweep(bent_path(), 5);
  back.frame = xz_at(60, 60);
  back.regions = {circle(1, 0, 0, 5)};
  back.extent1 = 0;
  back.extent2 = 1;
  const ShapePtr bent = sweep(back);
  CHECK_NEAR_TOL(precise_volume(*bent), kPi * 25 * (80 + 10 * kPi), 1e-6);
  // The start cap is at the profile, the end cap at the path's start.
  const std::vector<int> start = bent->find_faces("F5:start(r{c1})");
  const std::vector<int> end = bent->find_faces("F5:end(r{c1})");
  CHECK(start.size() == 1 && end.size() == 1);
  if (start.size() == 1 && end.size() == 1) {
    CHECK(near(bounding_box(Shape(bent->face(start.front()))).min.Y(), 60, 1e-9));
    CHECK(near(bounding_box(Shape(bent->face(end.front()))).max.X(), 0, 1e-9));
  }
  // Half of the part before the profile: the last 40 + 5 pi.
  back.extent2 = 0.5;
  CHECK_NEAR_TOL(precise_volume(*sweep(back)), kPi * 25 * (80 + 10 * kPi) / 2, 1e-6);
  // Forwards from the end there is nothing to sweep, also with the profile
  // off the end by less than the modelling tolerance.
  back.extent1 = 1;
  back.extent2 = 0;
  CHECK(throws_with([&] { sweep(back); }, "covers none of the path"));
  SweepSpec short_path = circle_sweep(line_path(0, 10), 2);
  short_path.frame.origin = gp_Pnt(10 - 5e-8, 0, 0);
  short_path.extent2 = 0;
  CHECK(throws_with([&] { sweep(short_path); }, "covers none of the path"));
  short_path.extent1 = 0;
  short_path.extent2 = 1;
  CHECK_NEAR_TOL(precise_volume(*sweep(short_path)), kPi * 4 * 10, 1e-6);

  // A rounded rectangle at the end of a path with a slight kink: the mitre
  // at the kink is a sliver OCCT does not build, so the corner is rounded.
  double length = 0;
  SweepSpec kinked;
  kinked.feature = "F7";
  kinked.path = kinked_path(length);
  const gp_Pnt top = kinked.path.back().curve.end;
  kinked.frame = xz_at(top.X(), top.Y());
  Region rounded;
  rounded.name = "r1";
  Loop loop;
  const auto line = [](double x0, double y0, double x1, double y1, const char* name) {
    Segment segment;
    segment.name = name;
    segment.start = gp_Pnt2d(x0, y0);
    segment.end = gp_Pnt2d(x1, y1);
    return segment;
  };
  const auto corner = [](double cx, double cy, double from, const char* name) {
    Segment segment;
    segment.name = name;
    segment.kind = SegmentKind::Arc;
    segment.center = gp_Pnt2d(cx, cy);
    segment.radius = 1;
    segment.start_angle = from;
    segment.end_angle = from + kPi / 2;
    return segment;
  };
  loop.segments = {line(2, -2, -2, -2, "c1"), corner(-2, -1, kPi, "c2"), line(-3, -1, -3, 1, "c3"),
                   corner(-2, 1, kPi / 2, "c4"), line(-2, 2, 2, 2, "c5"), corner(2, 1, 0, "c6"),
                   line(3, 1, 3, -1, "c7"), corner(2, -1, -kPi / 2, "c8")};
  rounded.loops = {loop};
  kinked.regions = {rounded};
  kinked.extent1 = 0;
  kinked.extent2 = 1;
  const double area = 6 * 4 - (4 - kPi);
  const ShapePtr tool = sweep(kinked);
  CHECK_NEAR_TOL(precise_volume(*tool), area * length, 1e-3);
  CHECK(faces_named(*tool, "F7:start(r1)") == 1 && faces_named(*tool, "F7:end(r1)") == 1);
  CHECK(!tool->find_faces("F7:side(c3)").empty());
  // The same forwards from the path's start.
  SweepSpec forward = kinked;
  forward.frame.origin = gp_Pnt(0, 0, 0);
  forward.frame.x_axis = gp_Dir(0, 0, -1);
  forward.frame.y_axis = gp_Dir(0, 1, 0);
  forward.extent1 = 1;
  forward.extent2 = 0;
  CHECK_NEAR_TOL(precise_volume(*sweep(forward)), area * length, 1e-3);

  // A circle there: neither mitred nor rounded corners build, the section
  // turns through the kink.
  SweepSpec circular = kinked;
  circular.regions = {circle(9, 0, 0, 2)};
  const ShapePtr tube = sweep(circular);
  CHECK_NEAR_TOL(precise_volume(*tube), kPi * 4 * length, 1e-3);
  CHECK(faces_named(*tube, "F7:start(r{c9})") == 1 && !tube->find_faces("F7:side(c9)").empty());

  // As a cut and a join: a block round the last 15 mm of the path.
  const ShapePtr block = extrude("F1", {rectangle(1, top.X() - 10, 10, 20, 20)}, -10, 10);
  const double inside = area * 15;
  const BooleanResult cut = boolean(BooleanOp::Cut, {block.get()}, *tool);
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() == 1) {
    CHECK(valid(*cut.pieces[0].shape));
    CHECK_NEAR_TOL(precise_volume(*cut.pieces[0].shape), 20 * 20 * 20 - inside, 1e-5);
  }
  const BooleanResult join = boolean(BooleanOp::Join, {block.get()}, *tool);
  CHECK(join.pieces.size() == 1);
  if (join.pieces.size() == 1) {
    CHECK(valid(*join.pieces[0].shape));
    CHECK_NEAR_TOL(precise_volume(*join.pieces[0].shape), 20 * 20 * 20 + area * length - inside, 1e-4);
  }
}

// The parallel orientation along paths that turn through the profile's
// plane: a translated rectangle, 4 wide along the path's plane and 6 across
// it.
void test_parallel_turns() {
  SweepSpec spec;
  spec.feature = "F5";
  spec.frame = yz();
  spec.regions = {rectangle(1, -3, -2, 6, 4)};
  spec.orientation = SweepOrientation::Parallel;
  // 120 degrees of a circle of radius 50 from the origin, facing +X at the
  // start: the path turns back in X after 90 degrees. At x the section is
  // the rectangle at y = 50 -+ sqrt(50^2 - x^2) (the second beyond x =
  // 25 sqrt 3): V = 6 (4 * 50 + int min(4, 2 sqrt(50^2 - x^2)) dx), the
  // copies overlapping beyond x0 = 50 sqrt(1 - 0.04^2).
  spec.path = {{"c9", arc3(gp_Pnt(0, 50, 0), gp_Dir(0, 0, 1), gp_Dir(0, -1, 0), 50, 0, 2 * kPi / 3)}};
  const double u0 = std::sqrt(1 - 0.04 * 0.04);
  const auto quarter = [](double u) { return (u * std::sqrt(1 - u * u) + std::asin(u)) / 2; };
  const double tail = 5000 * (quarter(1.0) - quarter(u0));
  const ShapePtr turned = sweep(spec);
  CHECK(valid(*turned));
  CHECK_NEAR_TOL(precise_volume(*turned), 6 * (200 + 4 * (50 * u0 - 25 * std::sqrt(3.0)) + tail), 1e-6);
  // Where it turns back the copy farthest along X is a face of its own.
  const std::string turn = face_name("F5", "turn", rectangle_region_name(1));
  CHECK(faces_named(*turned, turn) == 1);
  CHECK(faces_named(*turned, start_cap("F5", 1)) == 1 && faces_named(*turned, end_cap("F5", 1)) == 1);
  CHECK(turned->find_faces(side("F5", 1, 0)).size() == 2);
  CHECK(edge_names_unique(*turned));
  if (faces_named(*turned, turn) == 1) {
    const BoundingBox box = bounding_box(Shape(turned->face(turned->find_faces(turn).front())));
    CHECK(near(box.min.X(), 50, 1e-6) && near(box.max.X(), 50, 1e-6));
  }
  // The profile in the middle of a half circle, swept both ways: the same
  // as the half circle from its start.
  spec.path = {{"c9", arc3(gp_Pnt(0, 50, 0), gp_Dir(0, 0, 1), gp_Dir(0, -1, 0), 50, -kPi / 3, 2 * kPi / 3)}};
  const double half = 6 * (4 * 50 * u0 + tail);
  CHECK_NEAR_TOL(precise_volume(*sweep(spec)), 6 * 200 + half, 1e-6);
  // A path that only touches the profile's plane (an S of two quarters
  // meeting along +Y) moves the rectangle 100 along X: no turn face.
  spec.path = {{"c9", arc3(gp_Pnt(0, 50, 0), gp_Dir(0, 0, 1), gp_Dir(0, -1, 0), 50, 0, kPi / 2)},
               {"c10", arc3(gp_Pnt(100, 50, 0), gp_Dir(0, 0, -1), gp_Dir(-1, 0, 0), 50, 0, kPi / 2)}};
  const ShapePtr s_bend = sweep(spec);
  CHECK_NEAR_TOL(precise_volume(*s_bend), 24 * 100, 1e-6);
  CHECK(faces_named(*s_bend, turn) == 0);
  // Once round a circle the rectangle turns back twice and has no caps.
  spec.path = {{"c9", arc3(gp_Pnt(0, 30, 0), gp_Dir(0, 0, 1), gp_Dir(0, -1, 0), 30, 0, 2 * kPi)}};
  spec.extent2 = 0;
  const ShapePtr ring = sweep(spec);
  CHECK(valid(*ring));
  CHECK(ring->find_faces(start_cap("F5", 1)).empty() && ring->find_faces(turn).size() == 2);
  const double v0 = std::sqrt(1 - (2.0 / 30) * (2.0 / 30));
  const double ring_tail = 1800 * (quarter(1.0) - quarter(v0));
  CHECK_NEAR_TOL(precise_volume(*ring), 6 * (240 + 4 * 2 * 30 * v0 + 2 * ring_tail), 1e-6);
}

// An end scale and a second guide rail (mitcad#464).
void test_two_rails_and_end_scale() {
  // A circle of radius 4 scaled to half over 50: a frustum of radii 4 and 2.
  SweepSpec cone = circle_sweep(line_path(0, 50), 4);
  cone.scale = 0.5;
  CHECK_NEAR_TOL(precise_volume(*sweep(cone)), kPi * 50 / 3 * (16 + 8 + 4), 1e-5);
  // The profile inside the path: the scale is reached at both ends, 30 and
  // 20 from it; a circle of 5 grows to 10 both ways.
  SweepSpec middle = circle_sweep(line_path(-20, 30), 5);
  middle.scale = 2;
  CHECK_NEAR_TOL(precise_volume(*sweep(middle)), kPi * 50 / 3 * (25 + 50 + 100), 1e-5);
  // With a twist: a 10 mm square turned a quarter turn and halved over 50,
  // each section 100 (1 - s / 100)^2.
  SweepSpec turned;
  turned.feature = "F5";
  turned.frame = yz();
  turned.regions = {rectangle(1, -5, -5, 10, 10)};
  turned.path = line_path(0, 50);
  turned.twist = kPi / 2;
  turned.scale = 0.5;
  const ShapePtr shrunk = sweep(turned);
  CHECK_NEAR_TOL(precise_volume(*shrunk), 100 * 100 / 3.0 * (1 - 0.125), 1e-5);
  // Turned by t = 90 s / 50 degrees the section reaches 5 (1 - s / 100)
  // (cos t + sin t) up, at most 5.72184 (without the twist 5, at s = 0).
  CHECK(near(bounding_box(*shrunk).max.Y(), 5.72184, 1e-3));

  // Two rails beside a 4 x 10 rectangle (sketch x = -Z, y = +Y): from
  // Y = -5 and 5 out to -7 and 7 over 50. The profile moves with the first
  // rail and grows with the rails' distance, k = 1 + 0.008 x: sections
  // 40 k^2 (scale), 40 k (stretch, only across) or 40 (none).
  SweepSpec rails;
  rails.feature = "F5";
  rails.frame = yz();
  rails.regions = {rectangle(1, -2, -5, 4, 10)};
  rails.path = line_path(0, 50);
  rails.rail = {{"c2", line3(gp_Pnt(0, -5, 0), gp_Pnt(50, -7, 0))}};
  rails.rail2 = {{"c3", line3(gp_Pnt(0, 5, 0), gp_Pnt(50, 7, 0))}};
  const ShapePtr scaled = sweep(rails);
  CHECK_NEAR_TOL(precise_volume(*scaled), 40 * (1.4 * 1.4 * 1.4 - 1) / (3 * 0.008), 1e-5);
  const BoundingBox wide = bounding_box(*scaled);
  CHECK(near(wide.min.Y(), -7, 1e-6) && near(wide.max.Y(), 7, 1e-6) && near(wide.max.Z(), 2.8, 1e-6));
  CHECK(faces_named(*scaled, start_cap("F5", 1)) == 1 && faces_named(*scaled, end_cap("F5", 1)) == 1);
  rails.scaling = ProfileScaling::Stretch;
  CHECK_NEAR_TOL(precise_volume(*sweep(rails)), 40 * 60.0, 1e-5);
  rails.scaling = ProfileScaling::None;
  CHECK_NEAR_TOL(precise_volume(*sweep(rails)), 40 * 50.0, 1e-5);
  // The first rail straight, the second opening from 10 to 20 away: the
  // profile grows about the first rail's point, k = 1 + x / 50, up to
  // Y = 15 and Z = 4 at the end.
  rails.scaling = ProfileScaling::Scale;
  rails.rail = {{"c2", line3(gp_Pnt(0, -5, 0), gp_Pnt(50, -5, 0))}};
  rails.rail2 = {{"c3", line3(gp_Pnt(0, 5, 0), gp_Pnt(50, 15, 0))}};
  const ShapePtr opened = sweep(rails);
  CHECK_NEAR_TOL(precise_volume(*opened), 40 * 50 / 3.0 * 7, 1e-5);
  const BoundingBox one_side = bounding_box(*opened);
  CHECK(near(one_side.min.Y(), -5, 1e-6) && near(one_side.max.Y(), 15, 1e-6) &&
        near(one_side.max.Z(), 4, 1e-6));

  // Refused: rails that meet, a second rail alone, an end scale with a rail
  // and one out of range.
  rails.rail2 = rails.rail;
  CHECK(throws_with([&] { sweep(rails); }, "the guide rails meet"));
  SweepSpec alone = circle_sweep(line_path(0, 50), 4);
  alone.rail2 = {{"c3", line3(gp_Pnt(0, 5, 0), gp_Pnt(50, 15, 0))}};
  CHECK(throws_with([&] { sweep(alone); }, "needs a first one"));
  alone.rail = alone.rail2;
  alone.rail2.clear();
  alone.scale = 2;
  CHECK(throws_with([&] { sweep(alone); }, "an end scale is not taken"));
  cone.scale = 0;
  CHECK(throws_with([&] { sweep(cone); }, "between 0.01 and 100"));
}

// The point of a guide rail where it crosses the plane square to the path
// (mitcad#469).
void test_rail_plane() {
  // A circle of radius 5 round the path along x from 0 to 50, guided by an
  // arc of radius 65 about (25, -55) that bulges from y = 5 at the ends to
  // 10 in the middle; the arc runs from x = 50 to 0, against the path. The
  // rail's speed along the path varies, so its points at the fractions of
  // its length are not where it crosses the planes square to the path.
  const double radius = 65.0;
  const auto rail_y = [&](double x) { return -55.0 + std::sqrt(radius * radius - (x - 25) * (x - 25)); };
  SweepSpec spec = circle_sweep(line_path(0, 50), 5);
  spec.rail = {{"c2", arc3(gp_Pnt(25, -55, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), radius, std::atan2(60.0, 25.0),
                           std::atan2(60.0, -25.0))}};
  const ShapePtr fraction = sweep(spec);
  spec.rail_point = RailPoint::Plane;
  const ShapePtr plane = sweep(spec);
  CHECK(valid(*plane));
  // The distance from a point to the sweep's faces.
  const auto off = [](const Shape& shape, const gp_Pnt& p) {
    double nearest = std::numeric_limits<double>::infinity();
    for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More(); f.Next()) {
      BRepExtrema_DistShapeShape measure(BRepBuilderAPI_MakeVertex(p).Vertex(), f.Current());
      if (measure.IsDone()) {
        nearest = std::min(nearest, measure.Value());
      }
    }
    return nearest;
  };
  // The sections at the stations (eight along a line guided by one curve)
  // pass through the rail's crossings; the fraction rule's do not.
  for (const double x : {0.0, 6.25, 12.5, 25.0, 37.5, 50.0}) {
    const gp_Pnt q(x, rail_y(x), 0);
    CHECK(off(*plane, q) < 1e-6);
    if (x > 0.0 && x < 50.0 && x != 25.0) {
      CHECK(off(*fraction, q) > 1e-2);
    }
  }
  // V = pi * integral of y^2: the section is the circle scaled to y(x).
  const double s = 25 * 60 + radius * radius * std::asin(5.0 / 13.0);
  const double exact = kPi * ((radius * radius + 55 * 55) * 50 - 2 * 25 * 25 * 25 / 3.0 - 110 * s);
  CHECK_NEAR_TOL(precise_volume(*plane), exact, 1e-4);
  const BoundingBox box = bounding_box(*plane);
  CHECK(near(box.max.Y(), 10, 1e-4) && near(box.min.X(), 0, 1e-6) && near(box.max.X(), 50, 1e-6));
  // Two rails: the second the first mirrored across the path; the profile
  // moves with the first rail's crossing and sizes with the line across.
  spec.rail2 = {{"c3", arc3(gp_Pnt(25, 55, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), radius, std::atan2(-60.0, -25.0),
                            std::atan2(-60.0, 25.0))}};
  const ShapePtr between = sweep(spec);
  for (const double x : {12.5, 25.0, 43.75}) {
    CHECK(off(*between, gp_Pnt(x, rail_y(x), 0)) < 1e-6);
    CHECK(off(*between, gp_Pnt(x, -rail_y(x), 0)) < 1e-6);
  }
  CHECK_NEAR_TOL(precise_volume(*between), exact, 1e-4);
  // A rail that stops short of the path's end.
  spec.rail2.clear();
  spec.rail = {{"c2", line3(gp_Pnt(0, 5, 0), gp_Pnt(40, 8, 0))}};
  CHECK(throws_with([&] { sweep(spec); }, "does not reach the plane square to the path"));
}

void test_pipes() {
  // pipe_path: an 8 mm rod along the bent path.
  PipeSpec rod;
  rod.feature = "F2";
  rod.path = bent_path();
  rod.size = 8;
  const ShapePtr bar = pipe(rod);
  CHECK_NEAR_TOL(precise_volume(*bar), kPi * 16 * (80 + 10 * kPi), 1e-6);
  CHECK(faces_named(*bar, "F2:start") == 1 && faces_named(*bar, "F2:end") == 1);
  CHECK(!bar->find_faces("F2:side0").empty());
  CHECK(edge_names_unique(*bar));
  // pipe_hollow: 10 mm with a 1 mm wall along 50 mm.
  PipeSpec tube;
  tube.feature = "F2";
  tube.path = line_path(0, 50);
  tube.size = 10;
  tube.thickness = 1;
  const ShapePtr hollow = pipe(tube);
  CHECK_NEAR_TOL(precise_volume(*hollow), kPi * (25 - 16) * 50, 1e-6);
  CHECK(faces_named(*hollow, "F2:inner0") == 1);
  // A square of side 10 (mitcad#25: the size is the side); with the wall,
  // minus a square of side 8.
  tube.section = PipeSection::Square;
  CHECK_NEAR_TOL(precise_volume(*pipe(tube)), (100 - 64) * 50, 1e-6);
  CHECK(faces_named(*pipe(tube), "F2:side3") == 1 && faces_named(*pipe(tube), "F2:inner3") == 1);
  // An equilateral triangle of height 10: area h^2 / sqrt 3, a corner up
  // and the path at the middle of its height.
  tube.section = PipeSection::Triangular;
  tube.thickness = 0;
  const ShapePtr prism = pipe(tube);
  CHECK_NEAR_TOL(precise_volume(*prism), 100 / std::sqrt(3.0) * 50, 1e-6);
  CHECK(near(bounding_box(*prism).min.Z(), -5, 1e-6) && near(bounding_box(*prism).max.Z(), 5, 1e-6));
  tube.thickness = 3.5;
  CHECK(throws_with([&] { pipe(tube); }, "wall must be thinner"));
  // Round a circle: a torus without caps; three quarters of it, and a part
  // that runs back through the start.
  PipeSpec round;
  round.feature = "F2";
  round.path = {{"c1", arc3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), 30, 0, 2 * kPi)}};
  round.size = 4;
  const ShapePtr ring = pipe(round);
  CHECK_NEAR_TOL(precise_volume(*ring), kPi * 4 * 2 * kPi * 30, 1e-6);
  CHECK(ring->find_faces("F2:start").empty());
  round.extent1 = 0.75;
  CHECK_NEAR_TOL(precise_volume(*pipe(round)), kPi * 4 * 2 * kPi * 30 * 0.75, 1e-6);
  round.extent1 = 0.25;
  round.extent2 = 0.25;
  const ShapePtr arc = pipe(round);
  CHECK_NEAR_TOL(precise_volume(*arc), kPi * 4 * 2 * kPi * 30 * 0.5, 1e-6);
  // From (0, -30) round through (30, 0) to (0, 30); the caps lie in x = 0.
  CHECK(near(bounding_box(*arc).min.X(), 0, 1e-6) && near(bounding_box(*arc).max.X(), 32, 1e-6));
}

void test_coils() {
  // Diameter 40, 3 turns of pitch 10, a 4 mm circle on the diameter: the
  // section lies in the plane through the axis, so V = A 2 pi R 3
  // (mitcad#25: the volumes of the variant models).
  CoilSpec spring;
  spring.feature = "F1";
  spring.diameter = 40;
  spring.revolutions = 3;
  spring.pitch = 10;
  spring.size = 4;
  const ShapePtr helix = coil(spring);
  CHECK_NEAR_TOL(precise_volume(*helix), kPi * 4 * 2 * kPi * 20 * 3, 1e-5);
  CHECK(faces_named(*helix, "F1:start") == 1 && faces_named(*helix, "F1:end") == 1);
  CHECK(!helix->find_faces("F1:side0").empty());
  const BoundingBox box = bounding_box(*helix);
  CHECK(near(box.max.X(), 22, 1e-3) && near(box.min.Z(), -2, 2e-2) && near(box.max.Z(), 32, 2e-2));
  // Clockwise: the same volume (the hand: test_coils_with_flat_ends).
  spring.clockwise = true;
  const ShapePtr left = coil(spring);
  CHECK_NEAR_TOL(precise_volume(*left), kPi * 4 * 2 * kPi * 20 * 3, 1e-5);
  // A square of side 4 inside the diameter: its centre 20 - 2 from the axis.
  spring.clockwise = false;
  spring.section = CoilSection::Square;
  spring.position = CoilPosition::Inside;
  CHECK_NEAR_TOL(precise_volume(*coil(spring)), 16 * 2 * kPi * 18 * 3, 1e-5);
  CHECK(near(bounding_box(*coil(spring)).max.X(), 20, 1e-3));
  // Triangles of height 4 (a third of it from the base to the centre),
  // their radial extent centred on the diameter.
  const double triangle = 16 / std::sqrt(3.0);
  spring.section = CoilSection::TriangularExternal;
  spring.position = CoilPosition::OnCenter;
  CHECK_NEAR_TOL(precise_volume(*coil(spring)), triangle * 2 * kPi * (20 - 4.0 / 6) * 3, 1e-5);
  CHECK(near(bounding_box(*coil(spring)).max.X(), 22, 1e-3));
  spring.section = CoilSection::TriangularInternal;
  CHECK_NEAR_TOL(precise_volume(*coil(spring)), triangle * 2 * kPi * (20 + 4.0 / 6) * 3, 1e-5);
  // A cone widening by 5 degrees: the centre's radius 20 grows by
  // 30 tan 5 degrees on the way.
  spring.section = CoilSection::Circular;
  spring.angle = 5 * kPi / 180;
  CHECK_NEAR_TOL(precise_volume(*coil(spring)),
                 kPi * 4 * 2 * kPi * 3 * (20 + 30 * std::tan(spring.angle) / 2), 1e-4);
  spring.angle = 0;
  // A flat spiral: two turns, growing 6 per turn, a 4 mm circle.
  CoilSpec flat = spring;
  flat.position = CoilPosition::OnCenter;
  flat.spiral = true;
  flat.revolutions = 2;
  flat.pitch = 6;
  const ShapePtr spiral = coil(flat);
  CHECK_NEAR_TOL(precise_volume(*spiral), kPi * 4 * 2 * kPi * 2 * 26, 1e-4);
  CHECK(near(bounding_box(*spiral).max.Z(), 2, 1e-3));
  // Less than a turn (a knurl's groove, mitcad#2756): the sides that the
  // section's edges along the axis sweep are exact cylinders about the
  // axis, with their names; the others stay as swept. A triangle of height
  // 1 on diameter 22: its flat side at 10.5, its centroid at 11 - 1/6.
  CoilSpec groove;
  groove.feature = "F2";
  groove.diameter = 22;
  groove.revolutions = 0.5;
  groove.pitch = 40;
  groove.size = 1;
  groove.section = CoilSection::TriangularExternal;
  const auto cylinder_of = [](const Shape& shape, const std::string& name) -> std::optional<gp_Cylinder> {
    const std::vector<int> found = shape.find_faces(name);
    if (found.size() != 1) {
      return std::nullopt;
    }
    const BRepAdaptor_Surface surface(shape.face(found.front()));
    if (surface.GetType() != GeomAbs_Cylinder) {
      return std::nullopt;
    }
    return surface.Cylinder();
  };
  const auto on_z = [](const gp_Cylinder& cylinder) {
    return cylinder.Axis().Direction().IsParallel(gp::DZ(), 1e-12) && std::abs(cylinder.Location().X()) < 1e-12 &&
           std::abs(cylinder.Location().Y()) < 1e-12;
  };
  const ShapePtr knurl = coil(groove);
  CHECK(BRepCheck_Analyzer(knurl->occt()).IsValid());
  CHECK_NEAR_TOL(precise_volume(*knurl), 2 * kPi * (11 - 1.0 / 6) * 0.5 / std::sqrt(3.0), 1e-5);
  CHECK(faces_named(*knurl, "F2:start") == 1 && faces_named(*knurl, "F2:end") == 1);
  const std::optional<gp_Cylinder> bottom = cylinder_of(*knurl, "F2:side1");
  CHECK(bottom && near(bottom->Radius(), 10.5, 1e-12) && on_z(*bottom));
  CHECK(!cylinder_of(*knurl, "F2:side0") && !cylinder_of(*knurl, "F2:side2"));
  // The knurl's other groove, clockwise from z = -1: on the same cylinder.
  groove.clockwise = true;
  groove.frame.origin = gp_Pnt(0, 0, -1);
  const ShapePtr crossing = coil(groove);
  CHECK(BRepCheck_Analyzer(crossing->occt()).IsValid());
  const std::optional<gp_Cylinder> other = cylinder_of(*crossing, "F2:side1");
  CHECK(other && bottom && near(other->Radius(), bottom->Radius(), 1e-15) && on_z(*other));
  // A square: both its sides along the axis, inside and outside.
  groove.clockwise = false;
  groove.frame.origin = gp_Pnt(0, 0, 0);
  groove.section = CoilSection::Square;
  const ShapePtr square = coil(groove);
  CHECK(BRepCheck_Analyzer(square->occt()).IsValid());
  CHECK_NEAR_TOL(precise_volume(*square), 2 * kPi * 11 * 0.5, 1e-5);
  const std::optional<gp_Cylinder> inner = cylinder_of(*square, "F2:side1");
  const std::optional<gp_Cylinder> outer = cylinder_of(*square, "F2:side3");
  CHECK(inner && near(inner->Radius(), 10.5, 1e-12) && on_z(*inner));
  CHECK(outer && near(outer->Radius(), 11.5, 1e-12) && on_z(*outer));
  CHECK(!cylinder_of(*square, "F2:side0") && !cylinder_of(*square, "F2:side2"));
  // Overlapping turns and a section across the axis fail.
  spring.section = CoilSection::Square;
  spring.pitch = 2;
  CHECK(throws_with([&] { coil(spring); }, "pitch is smaller than its section"));
  spring.pitch = 10;
  spring.diameter = 2;
  CHECK(throws_with([&] { coil(spring); }, "reaches its axis"));
  flat.pitch = 3;
  CHECK(throws_with([&] { coil(flat); }, "spiral's pitch"));
}

// The faces of a shape named <feature>:<role>(...).
int faces_with(const Shape& shape, const std::string& prefix) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& name : shape.face_names(i)) {
      if (name.rfind(prefix, 0) == 0) {
        ++count;
        break;
      }
    }
  }
  return count;
}

// Helices (mitcad#4, #59): a circle of radius 1 eight from the
// axis in a plane through it, 4 turns of pitch 5. The profile stays in
// planes through the axis, so V = A * 2 pi * N * (the mean radius).
void test_helices() {
  HelixSweepSpec spec;
  spec.feature = "F1";
  spec.frame.x_axis = gp_Dir(1, 0, 0);
  spec.frame.y_axis = gp_Dir(0, 0, 1);
  spec.regions = {circle(1, 8, 0, 1)};
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  spec.pitch = 5;
  spec.revolutions = 4;
  const ShapePtr screw = helix_sweep(spec);
  CHECK_NEAR_TOL(precise_volume(*screw), kPi * 2 * kPi * 4 * 8, 1e-6);
  CHECK(faces_with(*screw, "F1:start(") == 1 && faces_with(*screw, "F1:end(") == 1);
  CHECK(faces_with(*screw, "F1:side(") >= 1);
  // The construction `freecad`, growing 1 a turn: the mean radius
  // is 10, the end 12 from the axis.
  spec.growth = 1;
  spec.freecad = true;
  const ShapePtr grown = helix_sweep(spec);
  CHECK_NEAR_TOL(precise_volume(*grown), kPi * 2 * kPi * 4 * 10, 1e-5);
  CHECK(faces_with(*grown, "F1:start(") == 1 && faces_with(*grown, "F1:end(") == 1);
  CHECK(faces_with(*grown, "F1:side(") >= 1);
  CHECK(near(bounding_box(*grown).max.Z(), 21, 1e-3) && near(bounding_box(*grown).max.X(), 13, 1e-3));
  // Reversed and narrowing half a millimetre a turn (the volumes and heights
  // were measured on the same helix made outside MitCad, by the construction
  // that `.FCStd` files of version 1.1 have; they are not worked out by a
  // formula): from a profile above the axis' base it goes down the axis;
  // from one at its base this construction takes it up the axis, widening.
  spec.growth = -0.5;
  spec.flip = true;
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, -1));
  spec.regions = {circle(1, 8, 80, 1)};
  const ShapePtr down = helix_sweep(spec);
  CHECK_NEAR_TOL(precise_volume(*down), 558.9404195932443, 1e-6);
  CHECK(near(bounding_box(*down).min.Z(), 59, 0.1));
  spec.regions = {circle(1, 8, 0, 1)};
  const ShapePtr up = helix_sweep(spec);
  CHECK_NEAR_TOL(precise_volume(*up), 710.6111727249141, 1e-6);
  CHECK(near(bounding_box(*up).max.Z(), 21, 0.1));
  spec.growth = std::numeric_limits<double>::infinity();
  CHECK(throws_with([&] { helix_sweep(spec); }, "growth"));
}

// The centre of the face of a shape that has the name, or nothing.
std::optional<gp_Pnt> face_center(const Shape& shape, const std::string& prefix) {
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& name : shape.face_names(i)) {
      if (name.rfind(prefix, 0) == 0) {
        GProp_GProps props;
        BRepGProp::SurfaceProperties(shape.face(i), props);
        return props.CentreOfMass();
      }
    }
  }
  return std::nullopt;
}

// Growing helices of the construction `freecad_0_21` (mitcad#2818), swept
// along a far spiral of one piece per turn with an auxiliary spine: the
// volume and the end cap's centre that an `.FCStd` file of version 0.21.2
// stores for a circle in a plane through the axis (on XZ, the axis Z). The
// end cap lies a fraction of a micrometre off the plane through the axis
// (the far frame's slight turn), which the construction `freecad` alone
// does not give.
void test_freecad_0_21_helices() {
  // Narrowing at 8 degrees, reversed: a circle of radius 1 ten out and 80
  // up, pitch 4, 3 turns down the axis.
  HelixSweepSpec spec;
  spec.feature = "F1";
  spec.frame.x_axis = gp_Dir(1, 0, 0);
  spec.frame.y_axis = gp_Dir(0, 0, 1);
  spec.freecad = true;
  spec.freecad_0_21 = true;
  spec.regions = {circle(1, 10, 80, 1)};
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, -1));
  spec.flip = true;
  spec.pitch = 4;
  spec.revolutions = 3;
  spec.growth = 4 * std::tan(-8.0 * kPi / 180.0);
  const ShapePtr helix = helix_sweep(spec);
  CHECK(BRepCheck_Analyzer(helix->occt()).IsValid());
  CHECK_NEAR_TOL(precise_volume(*helix), 542.2408097090844, 1e-7);
  const std::optional<gp_Pnt> cap = face_center(*helix, "F1:end(");
  CHECK(cap && cap->Distance(gp_Pnt(8.313509980, 0.000149635, 68)) < 1e-6);
}

// Mitcad's growing helices (mitcad#83): the profile, a circle of radius 1
// eight from the axis in a plane through it, moves out by the growth in
// proportion to the turn, whatever its height, the growth's sign and the
// direction, so V = A * 2 pi * N * (8 + N growth / 2) exactly, and after
// N = 4.25 turns the end cap's centre is a quarter turn round (right-handed
// about the direction of travel), 8 + N growth out and N pitch along.
void test_growing_helices() {
  HelixSweepSpec spec;
  spec.feature = "F1";
  spec.frame.x_axis = gp_Dir(1, 0, 0);
  spec.frame.y_axis = gp_Dir(0, 0, 1);
  spec.pitch = 5;
  spec.revolutions = 4.25;
  for (const double growth : {1.0, -0.5}) {
    for (const double height : {0.0, 80.0}) {
      for (const double way : {1.0, -1.0}) {
        for (const bool left : {false, true}) {
          spec.growth = growth;
          spec.regions = {circle(1, 8, height, 1)};
          spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, way));
          spec.flip = way < 0;
          spec.left_handed = left;
          const ShapePtr helix = helix_sweep(spec);
          const double end = 8 + 4.25 * growth;
          const double top = height + way * 4.25 * 5;
          CHECK_NEAR_TOL(precise_volume(*helix), kPi * 2 * kPi * 4.25 * (8 + end) / 2, 1e-6);
          CHECK(faces_with(*helix, "F1:start(") == 1 && faces_with(*helix, "F1:end(") == 1);
          CHECK(faces_with(*helix, "F1:side(") >= 1);
          const double turn = (left ? -1.0 : 1.0) * way;
          const std::optional<gp_Pnt> cap = face_center(*helix, "F1:end(");
          CHECK(cap && cap->Distance(gp_Pnt(0, turn * end, top)) < 1e-6);
          const BoundingBox box = bounding_box(*helix);
          CHECK(near(box.min.Z(), std::min(height, top) - 1, 1e-3));
          CHECK(near(box.max.Z(), std::max(height, top) + 1, 1e-3));
        }
      }
    }
  }
  // A ring (a circle of radius 2 with a hole of radius 1) and a square
  // beside it, two regions, 12 turns narrowing 0.25 a turn: the ring's mean
  // radius is 6.5, the square's (from 11 to 13) 10.5.
  spec.left_handed = false;
  spec.flip = false;
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  Region ring = circle(1, 8, 0, 2);
  ring.loops.push_back(circle(2, 8, 0, 1).loops.front());
  spec.regions = {ring, rectangle(3, 11, -1, 2, 2)};
  spec.revolutions = 12;
  spec.pitch = 6;
  spec.growth = -0.25;
  const ShapePtr coils = helix_sweep(spec);
  CHECK_NEAR_TOL(precise_volume(*coils), 3 * kPi * 2 * kPi * 12 * 6.5 + 4 * 2 * kPi * 12 * 10.5, 1e-6);
  CHECK(faces_with(*coils, "F1:start(") == 2 && faces_with(*coils, "F1:end(") == 2);
  // A profile across the axis (on XY, the axis Z) moves within its plane
  // as it turns and moves out, so the volume is its area times the rise;
  // after two turns it is 2 out and 10 up.
  Frame flat;
  spec.frame = flat;
  spec.regions = {circle(1, 8, 0, 1)};
  spec.revolutions = 2;
  spec.pitch = 5;
  spec.growth = 1;
  const ShapePtr risen = helix_sweep(spec);
  CHECK_NEAR_TOL(precise_volume(*risen), kPi * 10, 1e-6);
  const std::optional<gp_Pnt> top = face_center(*risen, "F1:end(");
  CHECK(top && top->Distance(gp_Pnt(10, 0, 10)) < 1e-6);
  spec.frame.x_axis = gp_Dir(1, 0, 0);
  spec.frame.y_axis = gp_Dir(0, 0, 1);
  // A profile centred on the axis moves out across its plane's normal.
  spec.left_handed = false;
  spec.flip = false;
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  spec.regions = {circle(1, 0, 0, 1)};
  spec.growth = 3;
  spec.revolutions = 1;
  spec.pitch = 10;
  CHECK_NEAR_TOL(precise_volume(*helix_sweep(spec)), kPi * 2 * kPi * 1.5, 1e-6);
  // Narrowing into the axis fails.
  spec.regions = {circle(1, 8, 0, 1)};
  spec.growth = -2;
  spec.revolutions = 4;
  CHECK(throws_with([&] { helix_sweep(spec); }, "narrows into its axis"));
}

// Flat ends (mitcad#235). A 1 x h rectangle from 5 to 6 out (on XZ, the
// axis Z), pitch 4, 2 turns, then a transition of a quarter turn and a flat
// part of three quarters: 3 turns in all, and the rise is 8 + 4 / 2 pi *
// (pi / 2) / 2 = 8.5. Every section in a plane through the axis is the
// union of the profile's copies there, so the volume is 5.5 times the
// integral of their union's height over a turn.
void test_helices_with_flat_ends() {
  HelixSweepSpec spec;
  spec.feature = "F1";
  spec.frame.x_axis = gp_Dir(1, 0, 0);
  spec.frame.y_axis = gp_Dir(0, 0, 1);
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  spec.pitch = 4;
  spec.revolutions = 2;
  spec.end_transition = kPi / 2;
  spec.end_flat = 1.5 * kPi;
  // Half a millimetre high: the copies do not meet.
  spec.regions = {rectangle(1, 5, 0, 1, 0.5)};
  const ShapePtr low = helix_sweep(spec);
  CHECK_NEAR_TOL(precise_volume(*low), 0.5 * 5.5 * 6 * kPi, 1e-6);
  CHECK(near(bounding_box(*low).max.Z(), 9.0, 1e-6));
  const std::optional<gp_Pnt> cap = face_center(*low, "F1:end(");
  CHECK(cap && cap->Distance(gp_Pnt(5.5, 0, 8.75)) < 1e-6);
  // Two millimetres high: the flat part passes through the last turn
  // (pieces fused). Over the first quarter turn the three copies are apart
  // (6); then the flat copy at 8.5 meets the one a turn before it once that
  // reaches 8.5 - 2, at 1.25 pi: 2 + (10.5 - (4 + 2 theta / pi)).
  spec.regions = {rectangle(1, 5, 0, 1, 2)};
  const ShapePtr tall = helix_sweep(spec);
  CHECK(BRepCheck_Analyzer(tall->occt()).IsValid());
  CHECK_NEAR_TOL(precise_volume(*tall), 5.5 * (6 * 1.25 * kPi + 3.9375 * kPi), 1e-6);
  CHECK(near(bounding_box(*tall).max.Z(), 10.5, 1e-6));
  CHECK(faces_with(*tall, "F1:start(") == 1 && faces_with(*tall, "F1:end(") == 1);
  // A start of the same kind and a growth that follows the rise: 1 out per
  // pitch of rise, so the end cap is 8.5 / 4 further out, and the flat
  // parts stay where they are (the start cap's centre a full turn round
  // from where the rise begins).
  spec.regions = {rectangle(1, 5, 0, 1, 0.5)};
  spec.start_flat = 1.5 * kPi;
  spec.start_transition = kPi / 2;
  spec.end_transition = 0;
  spec.end_flat = 0;
  spec.growth = 1;
  const ShapePtr grown = helix_sweep(spec);
  const std::optional<gp_Pnt> end = face_center(*grown, "F1:end(");
  CHECK(end && end->Distance(gp_Pnt(5.5 + 8.5 / 4, 0, 8.75)) < 1e-6);
  // The volume: the profile's area times its centre's path round the
  // axis, three quarters of a turn at 5.5, the transition's quarter on which
  // it moves out by 1 / 8 as the square of the angle (1 / 24 in the mean),
  // and 2 turns from 5.625 to 7.625: 58.9376 in all.
  CHECK_NEAR_TOL(precise_volume(*grown),
                 0.5 * 2 * kPi * (0.75 * 5.5 + 0.25 * (5.5 + 1.0 / 24) + 2 * 6.625), 1e-5);
  spec.growth = 0;
  spec.freecad = true;
  CHECK(throws_with([&] { helix_sweep(spec); }, "Mitcad's construction"));
  spec.freecad = false;
  spec.start_flat = -1;
  CHECK(throws_with([&] { helix_sweep(spec); }, "must not be negative"));
}

// A polygon c1..cn through the points (sketch coordinates).
Region polygon(const std::vector<gp_Pnt2d>& points) {
  Region region;
  region.name = "r{polygon}";
  Loop loop;
  for (std::size_t i = 0; i < points.size(); ++i) {
    Segment segment;
    segment.name = "c" + std::to_string(i + 1);
    segment.start = points[i];
    segment.end = points[(i + 1) % points.size()];
    loop.segments.push_back(segment);
  }
  region.loops.push_back(loop);
  return region;
}

// An M3 thread's groove (pitch 0.5005) with rounded roots and crests, on
// the XZ plane as x the radius and y the height: its base on radius r1 =
// 1.2294 from z = zm - 0.2368 to zm + 0.2368, its crest on r2 (1.5).
Region m3_groove(double zm, double r2 = 1.5) {
  const double r1 = 1.2294, p1 = 0.0313, p2 = 0.0625, zb = zm + 0.2368;
  const double c30 = std::sqrt(3.0) / 2.0;
  const gp_Pnt2d a(r1 + 0.5 * p1, zb - c30 * p1);
  const double t = (r2 - 0.5 * p2 - r1 - 0.5 * p1) / c30;
  const gp_Pnt2d b(a.X() + c30 * t, a.Y() - 0.5 * t);
  const double zc = b.Y() - c30 * p2;
  const auto mirror = [&](const gp_Pnt2d& p) { return gp_Pnt2d(p.X(), 2 * zm - p.Y()); };
  const auto line = [](const char* name, const gp_Pnt2d& s, const gp_Pnt2d& e) {
    Segment segment;
    segment.name = name;
    segment.start = s;
    segment.end = e;
    return segment;
  };
  const auto arc = [](const char* name, const gp_Pnt2d& c, double radius, double from, double to) {
    Segment segment;
    segment.name = name;
    segment.kind = SegmentKind::Arc;
    segment.center = c;
    segment.radius = radius;
    segment.start_angle = from * kPi / 180;
    segment.end_angle = to * kPi / 180;
    return segment;
  };
  Region region;
  region.name = "r{m3}";
  Loop loop;
  loop.segments = {line("c1", gp_Pnt2d(r1, 2 * zm - zb), gp_Pnt2d(r1, zb)),
                   arc("c2", gp_Pnt2d(r1 + p1, zb), p1, 180, 240),
                   line("c3", a, b),
                   arc("c4", gp_Pnt2d(r2 - p2, zc), p2, 0, 60),
                   line("c5", gp_Pnt2d(r2, zc), gp_Pnt2d(r2, 2 * zm - zc)),
                   arc("c6", gp_Pnt2d(r2 - p2, 2 * zm - zc), p2, -60, 0),
                   line("c7", mirror(b), mirror(a)),
                   arc("c8", gp_Pnt2d(r1 + p1, 2 * zm - zb), p1, 120, 180)};
  region.loops.push_back(loop);
  return region;
}

// A ring about Z from radius `inner` to `outer`, from z0 to z1 (a rod
// without `inner`).
ShapePtr ring_body(double inner, double outer, double z0, double z1) {
  Region section = circle(1, 0, 0, outer);
  if (inner > 0) {
    section.loops.push_back(circle(2, 0, 0, inner).loops.front());
  }
  return extrude("F1", {section}, z0, z1);
}

// Helices whose profile has a side on a cylinder of the body they are cut
// from or joined to (mitcad#60), about Z: the result is one valid solid
// of the body's volume less or plus the helix's (the helix swept without
// the body) within `tolerance`, or, where `left` is given, of that volume
// (a helix that runs out of the body at both ends).
void test_helices_on_cylinders() {
  struct Case {
    const char* what;
    BooleanOp op;
    ShapePtr body;
    Frame frame;
    Region profile;
    double pitch;
    double revolutions;
    double tolerance;
    double left = 0.0;
  };
  Frame xz; // the sketch's x the radius, its y the height
  xz.x_axis = gp_Dir(1, 0, 0);
  xz.y_axis = gp_Dir(0, 0, 1);
  // A triangle with its base on radius 5 from z = 4, `base` long, its apex
  // `apex` out from it.
  const auto triangle = [](double base, double apex) {
    return polygon({{5, 4}, {5 + apex, 4 + base / 2}, {5, 4 + base}});
  };
  const ShapePtr rod = ring_body(0, 5, 0, 20);
  const Case cases[] = {
      // A thread joined to a rod it lies on.
      {"joined thread", BooleanOp::Join, rod, xz, triangle(1, 0.6), 1.5, 6, 1e-6},
      // An external M3 thread whose crest is drawn 0.17 um outside the rod
      // it is cut into, from beyond one end of the rod past the other:
      // 4.267202 of the rod's 23.679755 mm3.
      {"M3 crest off the rod", BooleanOp::Cut, ring_body(0, 1.5, 0, 3.35), xz, m3_groove(-0.25, 1.50017), 0.5005,
       4.35 / 0.5005, 1e-4, 19.412553},
  };
  for (const Case& c : cases) {
    HelixSweepSpec spec;
    spec.feature = "F2";
    spec.frame = c.frame;
    spec.regions = {c.profile};
    spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
    spec.pitch = c.pitch;
    spec.revolutions = c.revolutions;
    const double body = precise_volume(*c.body);
    double expected = c.left;
    if (expected == 0.0) {
      const double helix = precise_volume(*helix_sweep(spec));
      expected = body + (c.op == BooleanOp::Cut ? -helix : helix);
    }
    spec.bodies = {c.body};
    try {
      const BooleanResult result = boolean(c.op, {c.body.get()}, *helix_sweep(spec));
      const bool one = result.pieces.size() == 1;
      const bool valid = one && detail::is_valid(result.pieces.front().shape->occt());
      const double volume = one ? precise_volume(*result.pieces.front().shape) : 0.0;
      const bool right = near(volume, expected, c.tolerance);
      if (!one || !valid || !right) {
        std::fprintf(stderr, "helix on a cylinder, %s: %zu pieces, %s, volume %.9g, expected %.9g\n", c.what,
                     result.pieces.size(), valid ? "valid" : "invalid", volume, expected);
        ++failures;
      }
    } catch (const std::exception& error) {
      std::fprintf(stderr, "helix on a cylinder, %s: %s\n", c.what, error.what());
      ++failures;
    }
  }
  // Turns that overlap: a triangle whose base on the cylinder is longer
  // than the pitch, cut from a rod. The tool is the union of its turns: at
  // radius r they cover N w(r) along the axis where the triangle's width
  // w(r) is at most the pitch, else (N - 1) pitch + w(r), N the (whole)
  // turns.
  struct Overlap {
    const char* what;
    BooleanOp op;
    ShapePtr body;
    double base_radius;
    double apex_radius;
    double base;
    double pitch;
    double turns;
  };
  const Overlap overlaps[] = {
      {"overlapping turns cut", BooleanOp::Cut, rod, 5, 4.4, 1.65, 1.5, 6},
  };
  for (const Overlap& o : overlaps) {
    HelixSweepSpec spec;
    spec.feature = "F2";
    spec.frame = xz;
    spec.regions = {polygon({{o.base_radius, 4}, {o.apex_radius, 4 + o.base / 2}, {o.base_radius, 4 + o.base}})};
    spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
    spec.pitch = o.pitch;
    spec.revolutions = o.turns;
    spec.bodies = {o.body};
    double tool = 0;
    constexpr int kSteps = 100000;
    const double depth = o.base_radius - o.apex_radius;
    for (int i = 0; i < kSteps; ++i) {
      const double t = (i + 0.5) / kSteps;
      const double r = o.apex_radius + depth * t;
      const double w = o.base * t;
      const double covered = w <= o.pitch ? o.turns * w : (o.turns - 1) * o.pitch + w;
      tool += 2 * kPi * r * covered * std::abs(depth) / kSteps;
    }
    const double body = precise_volume(*o.body);
    const double expected = o.op == BooleanOp::Cut ? body - tool : body + tool;
    try {
      const BooleanResult result = boolean(o.op, {o.body.get()}, *helix_sweep(spec));
      const bool one = result.pieces.size() == 1;
      const bool valid = one && detail::is_valid(result.pieces.front().shape->occt());
      const double volume = one ? precise_volume(*result.pieces.front().shape) : 0.0;
      if (!valid || !near(volume, expected, 1e-5)) {
        std::fprintf(stderr, "helix on a cylinder, %s: %zu pieces, %s, volume %.9g, expected %.9g\n", o.what,
                     result.pieces.size(), valid ? "valid" : "invalid", volume, expected);
        ++failures;
      }
    } catch (const std::exception& error) {
      std::fprintf(stderr, "helix on a cylinder, %s: %s\n", o.what, error.what());
      ++failures;
    }
  }
}

Frame xy_at(double z) {
  Frame frame;
  frame.origin = gp_Pnt(0, 0, z);
  return frame;
}

void test_lofts() {
  // loft_two_squares: a 40 mm square at z = 0 to a 20 mm one at z = 30.
  LoftSpec frustum;
  frustum.feature = "F5";
  LoftSection bottom;
  bottom.frame = xy_at(0);
  bottom.region = rectangle(1, -20, -20, 40, 40);
  LoftSection top;
  top.frame = xy_at(30);
  top.region = rectangle(5, -10, -10, 20, 20);
  frustum.sections = {bottom, top};
  const ShapePtr pyramid = loft(frustum);
  CHECK_NEAR_TOL(precise_volume(*pyramid), 30.0 / 3 * (1600 + 400 + 800), 1e-6);
  CHECK(faces_named(*pyramid, start_cap("F5", 1)) == 1 && faces_named(*pyramid, end_cap("F5", 5)) == 1);
  CHECK(faces_named(*pyramid, side("F5", 1, 0)) == 1);
  CHECK(edge_names_unique(*pyramid));

  // loft_three_circles: a smooth radius through 20, 10, 20 is convex, so
  // inside the two cones (ruled) and outside the waist's cylinder; the
  // parabola through them gives pi 7466.7.
  LoftSpec waist;
  waist.feature = "F5";
  for (const auto& [z, r] : {std::pair{0.0, 20.0}, {20.0, 10.0}, {40.0, 20.0}}) {
    LoftSection section;
    section.frame = xy_at(z);
    section.region = circle(1, 0, 0, r);
    waist.sections.push_back(section);
  }
  const double cones = kPi * 20 / 3 * (400 + 200 + 100) * 2;
  CHECK_NEAR_TOL(precise_volume(*loft(waist)), kPi * 22400 / 3, 1e-6);
  waist.ruled = true;
  CHECK_NEAR_TOL(precise_volume(*loft(waist)), cones, 1e-6);

  // loft_centerline: two 20 mm circles along a straight centre line.
  LoftSpec cylinder;
  cylinder.feature = "F5";
  LoftSection low;
  low.frame = xy_at(0);
  low.region = circle(1, 0, 0, 10);
  LoftSection high = low;
  high.frame = xy_at(40);
  cylinder.sections = {low, high};
  cylinder.centerline = {{"c1", line3(gp_Pnt(0, 0, 0), gp_Pnt(0, 0, 40))}};
  const ShapePtr along = loft(cylinder);
  CHECK_NEAR_TOL(precise_volume(*along), kPi * 100 * 40, 1e-6);
  CHECK(faces_named(*along, "F5:start(r{c1})") == 1);

  // A point at the end: a cone.
  LoftSpec cone;
  cone.feature = "F5";
  LoftSection tip;
  tip.kind = LoftSection::Kind::Point;
  tip.point = gp_Pnt(0, 0, 30);
  cone.sections = {low, tip};
  const ShapePtr pointed = loft(cone);
  CHECK_NEAR_TOL(precise_volume(*pointed), kPi * 100 * 30 / 3, 1e-6);
  CHECK(pointed->find_faces("F5:end(r{c1})").empty());

  // From the top face of a block to a sketch circle above it.
  const ShapePtr block = extrude("F2", {rectangle(1, -10, -10, 20, 20)}, 0, 10);
  LoftSpec onto;
  onto.feature = "F7";
  LoftSection face;
  face.kind = LoftSection::Kind::Face;
  face.body = block;
  face.face = end_cap("F2", 1);
  LoftSection square = top;
  square.frame = xy_at(40);
  onto.sections = {face, square};
  const ShapePtr from_face = loft(onto);
  CHECK_NEAR_TOL(precise_volume(*from_face), 30 * 400, 1e-6);
  CHECK(faces_named(*from_face, "F7:start(" + end_cap("F2", 1) + ")") == 1);
  CHECK(faces_named(*from_face, "F7:side(" + edge(side("F2", 1, 0), end_cap("F2", 1)) + ")") == 1);

  // Closed and ruled: four squares round the Z axis make a square ring.
  LoftSpec ring;
  ring.feature = "F5";
  ring.closed = true;
  ring.ruled = true;
  for (int i = 0; i < 4; ++i) {
    const double a = kPi / 2 * i;
    LoftSection section;
    section.frame.origin = gp_Pnt(30 * std::cos(a), 30 * std::sin(a), 0);
    section.frame.x_axis = gp_Dir(std::cos(a), std::sin(a), 0);
    section.frame.y_axis = gp_Dir(0, 0, 1);
    section.region = rectangle(1, -5, -5, 10, 10);
    ring.sections.push_back(section);
  }
  const ShapePtr closed = loft(ring);
  CHECK(closed->find_faces(start_cap("F5", 1)).empty());
  // Four ruled pieces, each 30 * 10 * 10 (the Jacobian of the linear blend
  // between squares a quarter turn apart is the distance from the axis).
  CHECK_NEAR_TOL(precise_volume(*closed), 12000, 1e-6);
  CHECK(closed->face_count() == 16 && edge_names_unique(*closed));
  ring.ruled = false;
  const ShapePtr round_ring = loft(ring);
  // Periodic piecewise cubic through four squares a quarter turn apart (the
  // corners follow Catmull-Rom curves, the sections matched corner for
  // corner): 16400 against 19200 for a C2 interpolation and 12000 ruled.
  CHECK_NEAR_TOL(precise_volume(*round_ring), 16400, 1e-6);
  {
    // Smooth where it closes: the surface's v derivatives at its two ends.
    const BRepAdaptor_Surface surface(round_ring->face(0));
    gp_Pnt p0, p1;
    gp_Vec du0, dv0, du1, dv1;
    const double u = (surface.FirstUParameter() + surface.LastUParameter()) / 2;
    surface.D1(u, surface.FirstVParameter(), p0, du0, dv0);
    surface.D1(u, surface.LastVParameter(), p1, du1, dv1);
    CHECK(p0.Distance(p1) < 1e-9 && dv0.Angle(dv1) < 1e-9);
  }
  CHECK(round_ring->face_count() == 4 && faces_named(*round_ring, side("F5", 1, 2)) == 1);
  CHECK(edge_names_unique(*round_ring));
  // Four circles round a ring: the stored closed loft of four circles of 10 mm
  // 30 mm from the axis has the volume 12880.53 (the sections' points follow
  // the periodic Catmull-Rom curves; the torus through them is 14804.41).
  LoftSpec tube;
  tube.feature = "F5";
  tube.closed = true;
  for (int i = 0; i < 4; ++i) {
    LoftSection section = ring.sections[static_cast<std::size_t>(i)];
    section.region = circle(1, 0, 0, 5);
    tube.sections.push_back(section);
  }
  const ShapePtr torus_like = loft(tube);
  CHECK_NEAR_TOL(precise_volume(*torus_like), 12880.53, 1e-6);
  CHECK(torus_like->face_count() == 1 && faces_named(*torus_like, "F5:side(c1)") == 1);
  // The same circles, open: three quarters of the ring, 9503.3178 (the first
  // and last pieces are the parabolas that arrive with the inner tangents).
  LoftSpec arc = tube;
  arc.closed = false;
  const ShapePtr open_ring = loft(arc);
  CHECK_NEAR_TOL(precise_volume(*open_ring), 9503.3178, 1e-6);
  CHECK(faces_named(*open_ring, "F5:side(c1)") == 1 && faces_named(*open_ring, "F5:start(r{c1})") == 1 && faces_named(*open_ring, "F5:end(r{c1})") == 1);

  // A surface loft: the side faces of a cylinder between two circles, a
  // shell without caps.
  LoftSpec sheet = cylinder;
  sheet.centerline.clear();
  sheet.solid = false;
  const ShapePtr surface = loft(sheet);
  GProp_GProps skin;
  BRepGProp::SurfaceProperties(surface->occt(), skin);
  CHECK_NEAR_TOL(skin.Mass(), 2 * kPi * 10 * 40, 1e-6);
  CHECK(surface->face_count() == 1 && faces_named(*surface, "F5:side(c1)") == 1);
  CHECK(surface->find_faces("F5:start(r{c1})").empty() && !TopExp_Explorer(surface->occt(), TopAbs_SOLID).More());

  // A section with a hole paired with one without (a hollow loft,
  // mitcad#3207, needs one in each: geometry.loft_hollow) lofts the outer
  // outlines (mitcad#5245): the same frustum, solid across the hole.
  LoftSpec holed = frustum;
  holed.sections[0].region.loops.push_back(circle(9, 0, 0, 5).loops.front());
  const ShapePtr outlines = loft(holed);
  CHECK_NEAR_TOL(precise_volume(*outlines), 30.0 / 3 * (1600 + 400 + 800), 1e-6);
  CHECK(faces_named(*outlines, start_cap("F5", 1)) == 1 && faces_named(*outlines, end_cap("F5", 5)) == 1);
  CHECK(outlines->find_faces("F5:side(c9)").empty());
}

// The bracket of ui_rib: a 60 x 40 x 5 base and a 5 x 40 x 40 plate on it.
ShapePtr bracket() {
  const ShapePtr base = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 5);
  const ShapePtr plate = extrude("F3", {rectangle(5, 0, 0, 5, 40)}, 5, 45);
  const BooleanResult joined = boolean(BooleanOp::Join, {base.get()}, *plate);
  return joined.pieces.at(0).shape;
}

// The midplane y = 20 of the bracket, sketch x along X and y along Z.
Frame midplane() {
  Frame frame;
  frame.origin = gp_Pnt(0, 20, 0);
  frame.x_axis = gp_Dir(1, 0, 0);
  frame.y_axis = gp_Dir(0, 0, 1);
  return frame;
}

void test_ribs() {
  const ShapePtr body = bracket();
  CHECK_NEAR(volume(*body), 20000);
  // ui_rib: the line (5, 35) - (35, 5) on the midplane, 4 thick, to the
  // corner: a triangle 30 x 30 / 2 * 4.
  RibSpec spec;
  spec.feature = "F6";
  spec.frame = midplane();
  spec.chains = {{{"c1", line3(gp_Pnt(5, 20, 35), gp_Pnt(35, 20, 5))}}};
  spec.thickness = 4;
  spec.bodies = {body};
  spec.flip = true;
  const ShapePtr web = rib(spec);
  CHECK_NEAR(volume(*web), 30.0 * 30.0 / 2 * 4);
  CHECK(faces_named(*web, "F6:side(c1)") == 1 && faces_named(*web, "F6:wall1") == 1);
  const BooleanResult joined = boolean(BooleanOp::Join, {body.get()}, *web);
  CHECK_NEAR(volume(*joined.pieces.at(0).shape), 20000 + 30.0 * 30.0 / 2 * 4);
  // Away from the corner nothing closes it off.
  spec.flip = false;
  CHECK(throws_with([&] { rib(spec); }, "does not end at faces of the bodies"));
  // A depth instead: a parallelogram 10 deep along the line.
  spec.depth = 10.0;
  spec.location = ThicknessLocation::Side1;
  const ShapePtr deep = rib(spec);
  CHECK_NEAR(volume(*deep), std::hypot(30.0, 30.0) * 10 * 4);
  // Side 1 is along the sketch normal, -Y.
  CHECK(near(bounding_box(*deep).min.Y(), 16, 1e-9) && near(bounding_box(*deep).max.Y(), 20, 1e-9));

  // Extend Ends (mitcad#1746): the line (10, 30) - (30, 10) stops 5 short
  // of the plate and the base along itself. As drawn, up to the next faces,
  // its tips at right angles to it cut two corners off the triangle: 400 *
  // 4; continued along it, the ends fill up to the slanted faces: the whole
  // triangle.
  RibSpec shorter;
  shorter.feature = "F8";
  shorter.frame = midplane();
  shorter.chains = {{{"c1", line3(gp_Pnt(10, 20, 30), gp_Pnt(30, 20, 10))}}};
  shorter.thickness = 4;
  shorter.bodies = {body};
  shorter.flip = true;
  CHECK_NEAR(volume(*rib(shorter)), 400.0 * 4);
  shorter.extend_ends = true;
  const ShapePtr filled = rib(shorter);
  CHECK_NEAR(volume(*filled), 30.0 * 30.0 / 2 * 4);
  CHECK(filled->notes().empty());
  const BooleanResult whole = boolean(BooleanOp::Join, {body.get()}, *filled);
  CHECK(whole.pieces.size() == 1);
  CHECK_NEAR(volume(*whole.pieces.at(0).shape), 20000 + 30.0 * 30.0 / 2 * 4);
  // The input bodies are left as they were.
  CHECK_NEAR(volume(*body), 20000);
  // End Offset -1: the faces each end stops at move 1 back along the line,
  // so the two corner triangles' legs (5 sqrt(2), along the line and the
  // tip) are 1 shorter: 400 + 2 * (5 sqrt(2) - 1)^2 / 2.
  shorter.end_offset = -1.0;
  CHECK_NEAR(volume(*rib(shorter)), (451.0 - 10 * std::sqrt(2.0)) * 4);
  shorter.end_offset = 0.0;
  // With a depth of 3 on the base alone, the start (up towards where the
  // plate is not) meets nothing and stays, with a note; the end fills down
  // to the base's top: 4 * (20 sqrt(2) * 3 + the strip 3 wide from the tip
  // to z = 5, 15 sqrt(2) - 4.5).
  const ShapePtr base_only = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 5);
  shorter.bodies = {base_only};
  shorter.depth = 3.0;
  const ShapePtr half = rib(shorter);
  CHECK_NEAR(volume(*half), 4 * (75 * std::sqrt(2.0) - 4.5));
  CHECK(half->notes().size() == 1);
  CHECK(!half->notes().empty() && half->notes().front().find("start") != std::string::npos &&
        half->notes().front().find("meets no face of the bodies") != std::string::npos);
  // Direction (mitcad#1746): a 100 x 40 x 10 base with two cylinders of
  // radius 10 on it, at x = 20 (to z = 60) and x = 80 (to z = 30); on the
  // plane y = 20 a slanted line from the first's outline at z = 50 to the
  // second's top edge, (30, 50) - (70, 30), grows straight down (-Z) up to
  // the next faces: the trapezoid under it down to the base, 40 * 30 * 4.
  // With Extend Ends the ends fill the slivers between the tips (x = 30 and
  // 70) and the cylinders' curved faces, across the 4 mm thickness: in all
  // 60 * the integral of 10 - sqrt(100 - t^2) for t from -2 to 2.
  const ShapePtr floor = extrude("F2", {rectangle(1, 0, 0, 100, 40)}, 0, 10);
  const ShapePtr tall = extrude("F3", {circle(5, 20, 20, 10)}, 10, 60);
  const ShapePtr low_boss = extrude("F4", {circle(6, 80, 20, 10)}, 10, 30);
  const ShapePtr one = boolean(BooleanOp::Join, {floor.get()}, *tall).pieces.at(0).shape;
  const ShapePtr bosses = boolean(BooleanOp::Join, {one.get()}, *low_boss).pieces.at(0).shape;
  CHECK_NEAR(volume(*bosses), 40000 + 7000 * kPi);
  RibSpec down;
  down.feature = "F9";
  down.frame = midplane();
  down.chains = {{{"c1", line3(gp_Pnt(30, 20, 50), gp_Pnt(70, 20, 30))}}};
  down.thickness = 4;
  down.bodies = {bosses};
  down.direction = gp_Dir(0, 0, -1);
  CHECK_NEAR(volume(*rib(down)), 40.0 * 30 * 4);
  down.extend_ends = true;
  const ShapePtr between = rib(down);
  const double slivers = 60 * (40 - 2 * std::sqrt(96.0) - 100 * std::asin(0.2));
  CHECK_NEAR(volume(*between), 40.0 * 30 * 4 + slivers);
  CHECK(between->notes().empty());
  const BooleanResult braced = boolean(BooleanOp::Join, {bosses.get()}, *between);
  CHECK(braced.pieces.size() == 1);
  CHECK_NEAR(volume(*braced.pieces.at(0).shape), 40000 + 7000 * kPi + 40.0 * 30 * 4 + slivers);
  // From the tall cylinder's top edge (mitcad#1857, GitHub #345): the line
  // (30, 60) - (70, 30). Continued, its start rises over the top face, and
  // only the wall below the top face's level closes it off: the start fills
  // from its tip (x = 30) up to the curved face and up to the top face's
  // level, z = 60 (mitcad#1888: not only below the line along the tangent
  // (-0.8, 0.6) through the edge, which left a step at the rim), nothing
  // above the top face, and no note. At t across the thickness the wall is
  // w = 10 - sqrt(100 - t^2) from the tip: the start fills 50 w (from the
  // base's top at z = 10 up to z = 60), the end 20 w - 3/8 w^2 under its
  // continuation; with the trapezoid 40 * 35 * 4.
  RibSpec rim = down;
  rim.chains = {{{"c1", line3(gp_Pnt(30, 20, 60), gp_Pnt(70, 20, 30))}}};
  const double w1 = 40 - 2 * std::sqrt(96.0) - 100 * std::asin(0.2);                    // integral of w
  const double w2 = 800 - 16.0 / 3 - 20 * (2 * std::sqrt(96.0) + 100 * std::asin(0.2)); // of w^2
  const ShapePtr from_rim = rib(rim);
  CHECK_NEAR(volume(*from_rim), 40.0 * 35 * 4 + 70 * w1 - 0.375 * w2);
  CHECK(from_rim->notes().empty());
  CHECK(near(bounding_box(*from_rim).max.Z(), 60, 1e-6));
  const BooleanResult rim_braced = boolean(BooleanOp::Join, {bosses.get()}, *from_rim);
  CHECK(rim_braced.pieces.size() == 1);
  CHECK_NEAR(volume(*rim_braced.pieces.at(0).shape), 40000 + 7000 * kPi + 40.0 * 35 * 4 + 70 * w1 - 0.375 * w2);
  // Without Extend Ends the start leaves the gap: 50 w less, with the end's.
  rim.extend_ends = false;
  CHECK_NEAR(volume(*rib(rim)), 40.0 * 35 * 4);
  // From the low cylinder's top edge the other way, (70, 30) - (30, 60):
  // the same rib, the end now the one from the top edge.
  rim.extend_ends = true;
  rim.chains = {{{"c1", line3(gp_Pnt(70, 20, 30), gp_Pnt(30, 20, 60))}}};
  const ShapePtr reversed = rib(rim);
  CHECK_NEAR(volume(*reversed), 40.0 * 35 * 4 + 70 * w1 - 0.375 * w2);
  CHECK(reversed->notes().empty());
  // End Offset +1 moves the faces the ends stop at 1 further along their
  // tangents (0.8 across, 0.6 up or down), the partly closed off end's as
  // the other's, but not the line where the bodies stop closing it off
  // (mitcad#1865). The end at the top edge fills 0.8 further into the wall
  // below the top face, from the base's top moved up to z = 10.6 up to the
  // top face's level where it is, z = 60, and nothing over the top face (no
  // lip up to 0.6 high inside the wall): at t across the thickness
  // 49.4 (w + 0.8). The other end runs W = 0.8 + w to the moved wall, from
  // the base's top moved down to z = 9.4: 20.6 W - 3/8 W^2. With no note.
  rim.end_offset = 1.0;
  const ShapePtr sunk = rib(rim);
  const double sunk_volume =
      40.0 * 35 * 4 + 69.4 * w1 - 0.375 * w2 + 4 * (0.8 * 49.4 + 20.6 * 0.8 - 0.375 * 0.8 * 0.8);
  CHECK_NEAR(volume(*sunk), sunk_volume);
  CHECK(sunk->notes().empty());
  CHECK(near(bounding_box(*sunk).max.Z(), 60, 1e-6));
  const BooleanResult sunk_braced = boolean(BooleanOp::Join, {bosses.get()}, *sunk);
  CHECK(sunk_braced.pieces.size() == 1);
  // Flipped it grows up, where nothing closes it off.
  down.flip = true;
  CHECK(throws_with([&] { rib(down); }, "does not end at faces of the bodies"));
  down.flip = false;
  // A direction along the line's chord gives the rib no width.
  down.direction = gp_Dir(gp_Vec(gp_Pnt(30, 20, 50), gp_Pnt(70, 20, 30)));
  CHECK(throws_with([&] { rib(down); }, "the rib's direction runs along its curves' chord"));

  // A web's free ends continued (mitcad#1968): on the base's top, the line
  // (15, 20) - (40, 20) 2 thick and 10 deep; its start reaches the plate
  // (x = 5), its end meets nothing and stays, with a note.
  RibSpec web_ends;
  web_ends.feature = "F9";
  web_ends.web = true;
  web_ends.frame = xy_at(5);
  web_ends.thickness = 2;
  web_ends.depth = 10.0;
  web_ends.extend_ends = true;
  web_ends.bodies = {body};
  web_ends.chains = {{{"c1", line3(gp_Pnt(15, 20, 5), gp_Pnt(40, 20, 5))}}};
  const ShapePtr reached = rib(web_ends);
  CHECK_NEAR(volume(*reached), 35.0 * 2 * 10);
  CHECK(reached->notes().size() == 1);
  CHECK(near(bounding_box(*reached).min.X(), 5, 1e-6));
  // From past the plate (x = -5): cut back to it, the piece outside
  // dropped (the tool loses the plate's material it crossed too).
  web_ends.chains = {{{"c1", line3(gp_Pnt(-5, 20, 5), gp_Pnt(40, 20, 5))}}};
  const ShapePtr cut_back = rib(web_ends);
  CHECK_NEAR(volume(*cut_back), 35.0 * 2 * 10);
  CHECK(near(bounding_box(*cut_back).min.X(), 5, 1e-6));
  // Without Extend Ends it stays as drawn, through the plate.
  web_ends.extend_ends = false;
  CHECK_NEAR(volume(*rib(web_ends)), 45.0 * 2 * 10);

  // Webs: two crossing lines 2 thick, 10 deep from the XY plane.
  RibSpec webs;
  webs.feature = "F7";
  webs.web = true;
  webs.thickness = 2;
  webs.depth = 10.0;
  webs.chains = {{{"c1", line3(gp_Pnt(0, 0, 0), gp_Pnt(40, 0, 0))}},
                 {{"c2", line3(gp_Pnt(20, -20, 0), gp_Pnt(20, 20, 0))}}};
  const ShapePtr cross = rib(webs);
  CHECK_NEAR(volume(*cross), 800 + 800 - 2 * 2 * 10);
  CHECK(faces_named(*cross, "F7:start(c1)") >= 1 && !cross->find_faces("F7:wall1(c2)").empty());
  // An arc web, side 1 (inside it).
  webs.chains = {{{"c3", arc3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), 20, 0, kPi / 2)}}};
  webs.location = ThicknessLocation::Side1;
  CHECK_NEAR(volume(*rib(webs)), kPi / 4 * (400 - 324) * 10);
  // Up to the next face: from the base's top (z = 5) a web under a roof at
  // z = 25..30 reaches it.
  const ShapePtr roof = extrude("F4", {rectangle(9, 0, 0, 60, 40)}, 25, 30);
  webs.chains = {{{"c1", line3(gp_Pnt(10, 20, 5), gp_Pnt(50, 20, 5))}}};
  webs.frame = xy_at(5);
  webs.depth.reset();
  webs.location = ThicknessLocation::Symmetric;
  webs.bodies = {body, roof};
  CHECK_NEAR(volume(*rib(webs)), 40 * 2 * 20);
  webs.flip = true;
  CHECK(throws_with([&] { rib(webs); }, "lies inside the bodies"));
}

// Extend Ends past the outline of a torus and of a freeform face
// (mitcad#1865): a boss of radius 15 about (20, 0), 23 high, its top edge
// rounded with radius 6 (a torus from z = 17 to 23, its tube's centre 9
// from the axis), and the same boss with every face a B-spline. A rib on
// the plane z = 20, 4 thick, from (-20, 0) to (0, 0), 20 deep along +Y:
// continued along +X, its end meets the rounding only below the boss's
// outline seen along X, where at the height z the boss is
// r = 9 + sqrt(36 - (z - 17)^2) wide. At each height the end fills from its
// tip (x = 0) up to the boss below y = r, 20 r - pi r^2 / 4, and nothing
// above r; the start meets nothing and stays, with a note.
void test_rib_outlines() {
  const ShapePtr post = extrude("F2", {circle(5, 20, 0, 15)}, 0, 23);
  FilletSet rounding;
  rounding.faces = {"F2:end(r{c5})"};
  rounding.radius = 6;
  const ShapePtr boss = fillet("F3", *post, {rounding});
  const ShapePtr freeform = std::make_shared<Shape>(BRepBuilderAPI_NurbsConvert(boss->occt(), true).Shape());
  const auto has_face = [](const Shape& shape, GeomAbs_SurfaceType type) {
    for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More(); f.Next()) {
      if (BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == type) {
        return true;
      }
    }
    return false;
  };
  CHECK(has_face(*boss, GeomAbs_Torus));
  CHECK(has_face(*freeform, GeomAbs_BSplineSurface) && !has_face(*freeform, GeomAbs_Torus));
  // The integrals of r and r^2 from z = 18 to 22 (s = z - 17 from 1 to 5).
  const auto g = [](double s) { return (s * std::sqrt(36 - s * s) + 36 * std::asin(s / 6)) / 2; };
  const double root = g(5) - g(1); // of sqrt(36 - s^2)
  const double r1 = 4 * 9 + root;
  const double r2 = 4 * (81 + 36) - (125.0 - 1) / 3 + 18 * root;
  const double filled = 20 * r1 - kPi / 4 * r2;
  RibSpec spec;
  spec.feature = "F6";
  spec.frame = xy_at(20);
  spec.chains = {{{"c1", line3(gp_Pnt(-20, 0, 20), gp_Pnt(0, 0, 20))}}};
  spec.thickness = 4;
  spec.depth = 20.0;
  spec.extend_ends = true;
  for (const ShapePtr& body : {boss, freeform}) {
    spec.bodies = {body};
    const ShapePtr ribbed = rib(spec);
    CHECK_NEAR_TOL(volume(*ribbed), 20.0 * 20 * 4 + filled, 1e-5);
    CHECK(ribbed->notes().size() == 1);
    CHECK(!ribbed->notes().empty() && ribbed->notes().front().find("start") != std::string::npos &&
          ribbed->notes().front().find("meets no face of the bodies") != std::string::npos);
    const BooleanResult joined = boolean(BooleanOp::Join, {body.get()}, *ribbed);
    CHECK(joined.pieces.size() == 1);
  }
}

// The extent across Y of a face of the shape named `name`; -1 without one.
double y_extent(const Shape& shape, const std::string& name) {
  const std::vector<int> faces = shape.find_faces(name);
  if (faces.size() != 1) {
    return -1.0;
  }
  const BoundingBox box = bounding_box(Shape(shape.face(faces.front())));
  return box.max.Y() - box.min.Y();
}

// Whether the point lies inside the shape.
bool inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

// Whether a coil's section of half height `half` (along the axis) lies at
// the axial height `z`, `radius` from the axis, at the angle `phi` about the
// frame's normal from its x axis (negative clockwise): the points a tenth
// of `half` inside it along the axis are in the coil, those a tenth
// outside it are not.
bool section_at(const Shape& coil, const Frame& frame, double radius, double phi, double z, double half) {
  const gp_Vec x(frame.x_axis);
  const gp_Vec y(frame.y_axis);
  const gp_Vec n(frame.normal());
  const gp_Pnt centre = frame.origin.Translated(x * (radius * std::cos(phi)) + y * (radius * std::sin(phi)) + n * z);
  const auto at = [&](double along) { return centre.Translated(n * along); };
  return inside(coil, centre) && inside(coil, at(0.9 * half)) && inside(coil, at(-0.9 * half)) &&
         !inside(coil, at(1.1 * half)) && !inside(coil, at(-1.1 * half));
}

// A coil's flat ends (mitcad#3361): 3 turns of pitch 10 round a 40 mm
// diameter, a 4 mm circle. A flat part of a quarter turn and a transition
// of a quarter turn at one end add half a turn and 10 / 2 pi * (pi / 2) /
// 2 = 1.25 of rise; the section stays in planes through the axis, so the
// volume is its area times its centre's path, 3.5 turns of radius 20.
void test_coils_with_flat_ends() {
  CoilSpec spring;
  spring.feature = "F1";
  spring.diameter = 40;
  spring.revolutions = 3;
  spring.pitch = 10;
  spring.size = 4;
  const ShapePtr plain = coil(spring);
  // The start only: on the plane over its quarter turn, then rising; the
  // end as before, half a turn further round and 1.25 higher.
  spring.start_flat = kPi / 2;
  spring.start_transition = kPi / 2;
  const ShapePtr start = coil(spring);
  CHECK(valid(*start));
  CHECK_NEAR_TOL(precise_volume(*start), kPi * 4 * 2 * kPi * 20 * 3.5, 1e-5);
  CHECK(faces_named(*start, "F1:start") == 1 && faces_named(*start, "F1:end") == 1);
  for (const double phi : {0.1, kPi / 4, kPi / 2 - 0.1}) {
    CHECK(section_at(*start, spring.frame, 20, phi, 0.0, 2.0));
  }
  // The coil without ends has risen there.
  for (const double phi : {kPi / 4, kPi / 2 - 0.1}) {
    CHECK(!section_at(*plain, spring.frame, 20, phi, 0.0, 2.0));
  }
  CHECK(near(bounding_box(*start).min.Z(), -2, 2e-2) && near(bounding_box(*start).max.Z(), 33.25, 1e-3));
  std::optional<gp_Pnt> cap = face_center(*start, "F1:end");
  CHECK(cap && cap->Distance(gp_Pnt(-20, 0, 31.25)) < 1e-5);
  // The end only, clockwise: the start as before, the last quarter turn
  // flat at 31.25.
  spring.start_flat = spring.start_transition = 0;
  spring.end_transition = kPi / 2;
  spring.end_flat = kPi / 2;
  spring.clockwise = true;
  const ShapePtr end = coil(spring);
  CHECK(valid(*end));
  CHECK_NEAR_TOL(precise_volume(*end), kPi * 4 * 2 * kPi * 20 * 3.5, 1e-5);
  for (const double phi : {6.5 * kPi + 0.1, 6.75 * kPi, 7 * kPi - 0.1}) {
    CHECK(section_at(*end, spring.frame, 20, -phi, 31.25, 2.0));
  }
  cap = face_center(*end, "F1:start");
  CHECK(cap && cap->Distance(gp_Pnt(20, 0, 0)) < 1e-5);
  cap = face_center(*end, "F1:end");
  CHECK(cap && cap->Distance(gp_Pnt(-20, 0, 31.25)) < 1e-5);
  // Both ends on a plane tilted 30 degrees about X, away from the origin:
  // a square of side 4, a cone widening 5 degrees; the flat parts keep
  // their radius, the end's 20 + 32.5 tan 5 degrees.
  CoilSpec tilted = spring;
  tilted.clockwise = false;
  tilted.section = CoilSection::Square;
  tilted.angle = 5 * kPi / 180;
  tilted.start_flat = tilted.start_transition = kPi / 2;
  tilted.frame.origin = gp_Pnt(5, 5, 5);
  tilted.frame.y_axis = gp_Dir(0, std::cos(kPi / 6), std::sin(kPi / 6));
  const ShapePtr both = coil(tilted);
  CHECK(valid(*both));
  CHECK(faces_named(*both, "F1:start") == 1 && faces_named(*both, "F1:end") == 1);
  const double wide = 20 + 32.5 * std::tan(tilted.angle);
  for (const double phi : {0.1, kPi / 4, kPi / 2 - 0.1}) {
    CHECK(section_at(*both, tilted.frame, 20, phi, 0.0, 2.0));
    CHECK(section_at(*both, tilted.frame, wide, 8 * kPi - phi, 32.5, 2.0));
  }
  // A flat part of three quarters of a turn: the turn after it passes
  // through it (1.25 higher a turn on), so the coil is swept in pieces and
  // fused: one solid, less than the volume of its 4 turns.
  spring.clockwise = false;
  spring.end_transition = spring.end_flat = 0;
  spring.start_flat = 1.5 * kPi;
  spring.start_transition = kPi / 2;
  const ShapePtr closed = coil(spring);
  CHECK(valid(*closed));
  CHECK(faces_named(*closed, "F1:start") == 1 && faces_named(*closed, "F1:end") == 1);
  CHECK(precise_volume(*closed) < kPi * 4 * 2 * kPi * 20 * 4 && precise_volume(*closed) > kPi * 4 * 2 * kPi * 20 * 3);
  CHECK(section_at(*closed, spring.frame, 20, kPi, 0.0, 2.0));
  // A flat part of a full turn, a spiral's ends and negative angles fail.
  spring.start_flat = 2 * kPi;
  CHECK(throws_with([&] { coil(spring); }, "less than a full turn"));
  spring.start_flat = -0.1;
  CHECK(throws_with([&] { coil(spring); }, "must not be negative"));
  spring.start_flat = kPi / 2;
  spring.spiral = true;
  spring.revolutions = 2;
  spring.pitch = 6;
  CHECK(throws_with([&] { coil(spring); }, "a spiral coil has no flat ends"));
  // A cone that the rise its ends add narrows into the axis: the square's
  // inner side starts 18 from it and comes 18 tan closer over 32.5 of rise
  // (over 30 without the ends it does not reach it).
  CoilSpec narrow = tilted;
  narrow.angle = -std::atan(18.0 / 31.0);
  CHECK(throws_with([&] { coil(narrow); }, "narrows it into its axis"));
  narrow.start_flat = narrow.start_transition = narrow.end_transition = narrow.end_flat = 0;
  CHECK(valid(*coil(narrow)));
}

// A rib's and a web's Draft Angle (mitcad#2102): the sides lean so that the
// wall is thicker where it meets the body, its thickness measured at the
// curves.
void test_rib_draft() {
  const double two = 2.0 * kPi / 180.0;
  // A straight rib on the plane y = 20 from (0, 30) to (40, 30), 4 thick,
  // Symmetric, 10 deep (up, +Z): 4 thick at its curve, 4 + 20 tan 2 deg at
  // the far end, its sides planes leaned 2 degrees off +Z; the faces keep
  // their names.
  RibSpec spec;
  spec.feature = "F6";
  spec.frame = midplane();
  spec.chains = {{{"c1", line3(gp_Pnt(0, 20, 30), gp_Pnt(40, 20, 30))}}};
  spec.thickness = 4;
  spec.depth = 10.0;
  spec.draft_angle = two;
  const ShapePtr drafted = rib(spec);
  CHECK(solids(*drafted).size() == 1);
  CHECK(BRepCheck_Analyzer(drafted->occt()).IsValid());
  CHECK_NEAR(volume(*drafted), 40.0 * 10 * (4 + 10 * std::tan(two)));
  for (const char* name : {"F6:side(c1)", "F6:wall1", "F6:wall2", "F6:tip0", "F6:tip1", "F6:end"}) {
    CHECK(faces_named(*drafted, name) == 1);
  }
  CHECK(std::abs(y_extent(*drafted, "F6:side(c1)") - 4) <= 1e-6);
  CHECK(std::abs(y_extent(*drafted, "F6:end") - (4 + 20 * std::tan(two))) <= 1e-6);
  CHECK(near(bounding_box(*drafted).min.Z(), 30, 1e-9) && near(bounding_box(*drafted).max.Z(), 40, 1e-9));
  for (const char* name : {"F6:wall1", "F6:wall2"}) {
    const std::vector<int> walls = drafted->find_faces(name);
    if (walls.size() != 1) {
      continue;
    }
    const BRepAdaptor_Surface wall(drafted->face(walls.front()));
    CHECK(wall.GetType() == GeomAbs_Plane);
    if (wall.GetType() == GeomAbs_Plane) {
      CHECK(near(std::abs(wall.Plane().Axis().Direction().Z()), std::sin(two), 1e-9));
    }
  }
  // Side 1 keeps its side at the curves on the sketch plane, both sides
  // leaning out from there: from y = 20 - 4 at the curve, the same volume.
  spec.location = ThicknessLocation::Side1;
  const ShapePtr side1 = rib(spec);
  CHECK_NEAR(volume(*side1), 40.0 * 10 * (4 + 10 * std::tan(two)));
  CHECK(std::abs(y_extent(*side1, "F6:side(c1)") - 4) <= 1e-6);
  spec.location = ThicknessLocation::Symmetric;
  // A negative angle narrows it; one that makes the sides meet before the
  // depth (2 / tan 15 deg = 7.5 from the curve) fails, saying so in words.
  spec.draft_angle = -two;
  CHECK_NEAR(volume(*rib(spec)), 40.0 * 10 * (4 - 10 * std::tan(two)));
  spec.draft_angle = -15.0 * kPi / 180.0;
  CHECK(throws_with([&] { rib(spec); }, "the draft angle closes the rib before its depth"));
  spec.draft_angle = two;

  // To Next onto the cylindrical walls of two bosses, with Extend Ends: the
  // rib of test_ribs grown straight down between them, drafted 2 degrees:
  // a valid solid that joins the bosses into one body, larger than without
  // the draft, with no note.
  const ShapePtr floor = extrude("F2", {rectangle(1, 0, 0, 100, 40)}, 0, 10);
  const ShapePtr tall = extrude("F3", {circle(5, 20, 20, 10)}, 10, 60);
  const ShapePtr low_boss = extrude("F4", {circle(6, 80, 20, 10)}, 10, 30);
  const ShapePtr one = boolean(BooleanOp::Join, {floor.get()}, *tall).pieces.at(0).shape;
  const ShapePtr bosses = boolean(BooleanOp::Join, {one.get()}, *low_boss).pieces.at(0).shape;
  RibSpec down;
  down.feature = "F9";
  down.frame = midplane();
  down.chains = {{{"c1", line3(gp_Pnt(30, 20, 50), gp_Pnt(70, 20, 30))}}};
  down.thickness = 4;
  down.bodies = {bosses};
  down.direction = gp_Dir(0, 0, -1);
  down.extend_ends = true;
  const double plain = volume(*rib(down));
  down.draft_angle = two;
  const ShapePtr braced = rib(down);
  CHECK(BRepCheck_Analyzer(braced->occt()).IsValid());
  CHECK(solids(*braced).size() == 1);
  CHECK(braced->notes().empty());
  CHECK(volume(*braced) > plain + 1.0);
  const BooleanResult joined = boolean(BooleanOp::Join, {bosses.get()}, *braced);
  CHECK(joined.pieces.size() == 1);
  // Just over the floor below the middle of the line (x = 50, 30 below
  // it), the rib is 4 + 2 * 29.9 tan 2 deg = 6.09 thick: 1.5 off the
  // midplane is material, 3.1 is not.
  CHECK(inside(*braced, gp_Pnt(50, 21.5, 10.1)) && !inside(*braced, gp_Pnt(50, 23.1, 10.1)));
  CHECK(inside(*braced, gp_Pnt(50, 18.5, 10.1)) && !inside(*braced, gp_Pnt(50, 16.9, 10.1)));

  // A web grid on a 100 x 100 x 5 plate: a square of four lines meeting in
  // mitred corners and two lines across it from side to side, 2 thick and
  // 10 deep, drafted 1.5 degrees. Its curves lie on the plate, so it
  // narrows as it grows: at z = 5 + h a wall is 2 - 2 h tan 1.5 deg thick,
  // 1.476 at the top.
  const double grid_angle = 1.5 * kPi / 180.0;
  const ShapePtr plate = extrude("F2", {rectangle(1, 0, 0, 100, 100)}, 0, 5);
  RibSpec grid;
  grid.feature = "F7";
  grid.web = true;
  grid.frame = xy_at(5);
  grid.thickness = 2;
  grid.depth = 10.0;
  grid.bodies = {plate};
  grid.draft_angle = grid_angle;
  grid.chains = {{{"c1", line3(gp_Pnt(10, 10, 5), gp_Pnt(90, 10, 5))}},
                 {{"c2", line3(gp_Pnt(90, 10, 5), gp_Pnt(90, 90, 5))}},
                 {{"c3", line3(gp_Pnt(90, 90, 5), gp_Pnt(10, 90, 5))}},
                 {{"c4", line3(gp_Pnt(10, 90, 5), gp_Pnt(10, 10, 5))}},
                 {{"c5", line3(gp_Pnt(50, 10, 5), gp_Pnt(50, 90, 5))}},
                 {{"c6", line3(gp_Pnt(10, 50, 5), gp_Pnt(90, 50, 5))}}};
  const ShapePtr webs = rib(grid);
  CHECK(BRepCheck_Analyzer(webs->occt()).IsValid());
  CHECK(solids(*webs).size() == 1);
  const BooleanResult ribbed = boolean(BooleanOp::Join, {plate.get()}, *webs);
  CHECK(ribbed.pieces.size() == 1);
  if (ribbed.pieces.size() == 1) {
    const Shape& body = *ribbed.pieces.at(0).shape;
    CHECK(BRepCheck_Analyzer(body.occt()).IsValid());
    // A wall across the plate: 0.85 off its curve is inside it at the
    // foot, outside at the top.
    CHECK(inside(body, gp_Pnt(50.85, 30, 5.2)) && !inside(body, gp_Pnt(50.85, 30, 14.9)));
    CHECK(inside(body, gp_Pnt(30, 49.15, 5.2)) && !inside(body, gp_Pnt(30, 49.15, 14.9)));
    // The mitred corner at (10, 10): its outer corner on both axes at 10
    // less half the wall's thickness there, 9.008 at z = 5.3 and 9.257 at
    // z = 14.8: filled at the foot, narrower at the top.
    CHECK(inside(body, gp_Pnt(9.1, 9.1, 5.3)));
    CHECK(!inside(body, gp_Pnt(9.1, 9.1, 14.8)) && inside(body, gp_Pnt(9.3, 9.3, 14.8)));
    CHECK(near(bounding_box(body).max.Z(), 15, 1e-9));
  }
  CHECK(near(bounding_box(*webs).min.X(), 9, 1e-6) && near(bounding_box(*webs).max.X(), 91, 1e-6));

  // A web drawn above a 60 x 40 x 5 plate, on z = 20, grown down (Flip) up
  // to the plate: its curves meet no body, so it widens as it grows, 2
  // thick at its curves and 2 + 30 tan 1.5 deg at the plate, 15 below.
  const ShapePtr base = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 5);
  RibSpec hanging;
  hanging.feature = "F8";
  hanging.web = true;
  hanging.frame = xy_at(20);
  hanging.thickness = 2;
  hanging.flip = true;
  hanging.bodies = {base};
  hanging.draft_angle = grid_angle;
  hanging.chains = {{{"c1", line3(gp_Pnt(10, 20, 20), gp_Pnt(50, 20, 20))}}};
  const ShapePtr wall = rib(hanging);
  CHECK(BRepCheck_Analyzer(wall->occt()).IsValid());
  CHECK_NEAR(volume(*wall), 40.0 * 15 * (2 + 15 * std::tan(grid_angle)));
  CHECK(std::abs(y_extent(*wall, "F8:start(c1)") - 2) <= 1e-6);
  const BoundingBox box = bounding_box(*wall);
  CHECK(std::abs(box.max.Y() - box.min.Y() - (2 + 30 * std::tan(grid_angle))) <= 1e-6);
  CHECK(near(box.min.Z(), 5, 1e-9) && near(box.max.Z(), 20, 1e-9));
  // Narrowing (a negative angle) so much that its sides meet before the
  // plate: it runs no further than where they are 0.2 apart, 6.8 below,
  // and no face closes it off by then.
  hanging.draft_angle = -grid_angle * 5;
  CHECK(throws_with([&] { rib(hanging); }, "the draft angle closes the web before it reaches the faces of the bodies"));
  // A Depth past where they meet.
  hanging.depth = 10.0;
  CHECK(throws_with([&] { rib(hanging); }, "the draft angle closes the web before its depth"));
}

// A B-spline as a path curve.
ModelCurve bspline3(const occ::handle<Geom_BSplineCurve>& curve) {
  ModelCurve model;
  model.kind = ModelCurveKind::BSpline;
  model.degree = curve->Degree();
  for (int i = 1; i <= curve->NbPoles(); ++i) {
    model.poles.push_back(curve->Pole(i));
    if (curve->IsRational()) {
      model.weights.push_back(curve->Weight(i));
    }
  }
  for (const double k : curve->KnotSequence()) {
    model.knots.push_back(k);
  }
  return model;
}

// A helix on the cylinder of `radius` about +Z from (radius, 0, 0),
// counter-clockwise, `turns` turns rising `pitch` each, as a B-spline.
ModelCurve helix3(double radius, double pitch, double turns) {
  const occ::handle<Geom_Surface> surface =
      new Geom_CylindricalSurface(gp_Ax3(gp::Origin(), gp::DZ(), gp::DX()), radius);
  const gp_Vec2d direction(2 * kPi, pitch);
  const occ::handle<Geom2d_Line> line = new Geom2d_Line(gp_Pnt2d(0, 0), gp_Dir2d(direction));
  TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(line, surface, 0.0, turns * direction.Magnitude()).Edge();
  BRepLib::BuildCurves3d(edge, 1.0e-8, GeomAbs_C2, 14, 400);
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  return bspline3(GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(curve, first, last)));
}

// A face through the Z axis from z = 0 to `length`, made of the lines
// through it of half-length `half` at z, turned by `twist` z / length
// from the X axis: its normal along the axis turns with z.
ShapePtr twisted_face(double length, double half, double twist) {
  BRepOffsetAPI_ThruSections loft(false, false, 1.0e-7);
  constexpr int kSections = 17;
  for (int i = 0; i < kSections; ++i) {
    const double z = length * i / (kSections - 1);
    const double a = twist * z / length;
    const gp_Vec d(half * std::cos(a), half * std::sin(a), 0);
    const gp_Pnt c(0, 0, z);
    loft.AddWire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(c.Translated(-d), c.Translated(d)).Edge()).Wire());
  }
  loft.Build();
  TopoDS_Face face;
  for (TopExp_Explorer f(loft.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    face = TopoDS::Face(f.Current());
  }
  return std::make_shared<Shape>(face, std::vector<Shape::NamedFace>{{face, {"F3:twisted"}}});
}

// Guide surfaces (mitcad#157): the profile keeps its place in the frame
// of the path's tangent and the surface's normal.
void test_guide_surfaces() {
  // A thread-like rectangle in the XZ plane, beside a cylinder of radius
  // 10, swept along a helix on it guided by the cylinder: a screw motion,
  // so V = A * 2 pi * N * (the mean radius) = 4 * 2 pi * 2 * 11, the
  // helix sweep's solid.
  const ShapePtr cylinder = extrude("F2", {circle(1, 0, 0, 10)}, -1, 20);
  SweepSpec thread;
  thread.feature = "F5";
  thread.frame.x_axis = gp_Dir(1, 0, 0);
  thread.frame.y_axis = gp_Dir(0, 0, 1);
  thread.regions = {rectangle(1, 10, -1, 2, 2)};
  thread.path = {{"E{F2:side(c1)}", helix3(10, 5, 2)}};
  thread.guide = {{cylinder, "F2:side(c1)"}};
  const ShapePtr guided = sweep(thread);
  CHECK(BRepCheck_Analyzer(guided->occt()).IsValid());
  CHECK_NEAR_TOL(precise_volume(*guided), 4 * 2 * kPi * 2 * 11, 1e-6);
  HelixSweepSpec screw;
  screw.feature = "F6";
  screw.frame = thread.frame;
  screw.regions = thread.regions;
  screw.axis = gp_Ax1(gp::Origin(), gp::DZ());
  screw.pitch = 5;
  screw.revolutions = 2;
  CHECK_NEAR_TOL(precise_volume(*guided), precise_volume(*helix_sweep(screw)), 1e-6);
  CHECK(faces_with(*guided, "F5:start(") == 1 && faces_with(*guided, "F5:end(") == 1);
  CHECK(faces_named(*guided, side("F5", 1, 0)) >= 1 && edge_names_unique(*guided));
  CHECK(near(bounding_box(*guided).max.Z(), 11, 1e-4));

  // A rectangle swept along the Z axis on a face that twists about it by
  // a quarter turn: a twisted prism, V = A L, its end turned a quarter:
  // the long sides along Y. Without the guide surface it does not turn.
  const double length = 40;
  const ShapePtr twisted = twisted_face(length, 6, kPi / 2);
  SweepSpec prism;
  prism.feature = "F5";
  prism.regions = {rectangle(1, -4, -1, 8, 2)};
  prism.path = {{"c1", line3(gp_Pnt(0, 0, 0), gp_Pnt(0, 0, length))}};
  prism.guide = {{twisted, "F3:twisted"}};
  const ShapePtr turned = sweep(prism);
  CHECK(BRepCheck_Analyzer(turned->occt()).IsValid());
  CHECK_NEAR_TOL(precise_volume(*turned), 16 * length, 1e-5);
  const auto end_box = [](const Shape& shape) {
    return bounding_box(Shape(shape.face(shape.find_faces(end_cap("F5", 1)).front())));
  };
  CHECK(near(end_box(*turned).max.X(), 1, 1e-3) && near(end_box(*turned).max.Y(), 4, 1e-3));
  prism.guide.clear();
  CHECK(near(end_box(*sweep(prism)).max.X(), 4, 1e-6));

  // A path beside the guide surface (mitcad#161: a thread's crest guided
  // by its flank) takes the surface's normal at its nearest points: the
  // helix of radius 11 through the rectangle's middle beside the cylinder
  // makes the same screw motion.
  thread.path = {{"c1", helix3(11, 5, 2)}};
  const ShapePtr beside = sweep(thread);
  CHECK(BRepCheck_Analyzer(beside->occt()).IsValid());
  CHECK_NEAR_TOL(precise_volume(*beside), 4 * 2 * kPi * 2 * 11, 1e-5);
  CHECK(near(bounding_box(*beside).max.Z(), 11, 1e-3));

  // A profile taller than the pitch (6 against 5): the turns overlap, and
  // the sweep is their union, a ring of radii 10 and 12 over 2 * 5 + 6 - 5
  // of height at each angle: V = pi (12^2 - 10^2) 11 (not twice the
  // screw solid of one turn).
  SweepSpec tall = thread;
  tall.regions = {rectangle(1, 10, -3, 2, 6)};
  tall.path = {{"E{F2:side(c1)}", helix3(10, 5, 2)}};
  const ShapePtr overlapping = sweep(tall);
  CHECK(BRepCheck_Analyzer(overlapping->occt()).IsValid());
  CHECK_NEAR_TOL(precise_volume(*overlapping), kPi * (144 - 100) * 11, 1e-4);
  CHECK(faces_with(*overlapping, "F5:start(") == 1 && faces_with(*overlapping, "F5:end(") == 1);

  // A rail or the parallel orientation do not go with guide surfaces.
  prism.guide = {{twisted, "F3:twisted"}};
  prism.path = {{"c1", line3(gp_Pnt(0, 0, 0), gp_Pnt(0, 0, length))}};
  prism.orientation = SweepOrientation::Parallel;
  CHECK(throws_with([&] { sweep(prism); }, "parallel orientation"));
  prism.orientation = SweepOrientation::Perpendicular;
  prism.rail = {{"c2", line3(gp_Pnt(0, 5, 0), gp_Pnt(0, 5, length))}};
  CHECK(throws_with([&] { sweep(prism); }, "not both"));
  prism.rail.clear();
  prism.guide = {{twisted, "F3:nothing"}};
  CHECK(throws_with([&] { sweep(prism); }, "does not exist"));
}

// A nut's thread swept along the crest of the mating thread beside it,
// guided by a surface about the axis, its profile taller than the pitch
// (mitcad#2836): a band 5.25 high (pitch 5) from radius 10.2 to 12 with a
// tooth reaching in to radius 9.4, in the XZ plane. The helix of radius 10
// (3 turns from z = 0) passes 0.2 beside the band where it crosses the
// plane at z = 5 and z = 10, equally near the profile; the middle of the
// profile's bounds is nearer the second. The profile lies at the first
// along the path, so the turns reach from z = 5 - 0.1 - 5 down to
// 20.15 up. The sweep is the screw motion: the union of the turns, the
// band (N - 1) pitch + 5.25 high at each angle and the tooth's turns by
// Pappus, V = pi (12^2 - 10.2^2) 15.25 + 3 * 2 pi * 9.9333 * 1.28.
void test_guided_helix_over_itself() {
  const ShapePtr cylinder = extrude("F2", {circle(1, 0, 0, 9)}, -1, 25);
  SweepSpec nut;
  nut.feature = "F5";
  nut.frame.x_axis = gp_Dir(1, 0, 0);
  nut.frame.y_axis = gp_Dir(0, 0, 1);
  nut.regions = {polygon({{12, 4.9}, {12, 10.15}, {10.2, 10.15}, {10.2, 9.1}, {9.4, 7.5}, {10.2, 5.9}, {10.2, 4.9}})};
  nut.path = {{"c1", helix3(10, 5, 3)}};
  nut.guide = {{cylinder, "F2:side(c1)"}};
  const ShapePtr swept = sweep(nut);
  CHECK(BRepCheck_Analyzer(swept->occt()).IsValid());
  const double band = kPi * (144 - 10.2 * 10.2) * 15.25;
  const double tooth = 3 * 2 * kPi * (10.2 + 10.2 + 9.4) / 3 * (0.5 * 3.2 * 0.8);
  CHECK_NEAR_TOL(precise_volume(*swept), band + tooth, 1e-4);
  CHECK(near(bounding_box(*swept).min.Z(), -0.1, 1e-3));
  CHECK(near(bounding_box(*swept).max.Z(), 20.15, 1e-3));
  CHECK(faces_with(*swept, "F5:start(") == 1 && faces_with(*swept, "F5:end(") == 1);
}

// The distance from `point` to the nearest face of the shape named `name`;
// -1 without one.
double distance_to(const Shape& shape, const std::string& name, const gp_Pnt& point) {
  double best = -1.0;
  const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(point).Vertex();
  for (const int i : shape.find_faces(name)) {
    BRepExtrema_DistShapeShape distance(vertex, shape.face(i));
    if (distance.IsDone() && (best < 0.0 || distance.Value() < best)) {
      best = distance.Value();
    }
  }
  return best;
}

// An ellipse about `center` in a plane of constant Z, its major axis along
// X, from `first` to `last` (whole: closed), as a model curve.
ModelCurve ellipse3(const gp_Pnt& center, double major, double minor, double first = 0.0, double last = 2 * kPi) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Conic;
  curve.center = center;
  curve.normal = gp_Dir(0, 0, 1);
  curve.x_axis = gp_Dir(1, 0, 0);
  curve.major = major;
  curve.minor = minor;
  curve.first = first;
  curve.last = last;
  curve.closed = last - first >= 2 * kPi - 1e-12;
  return curve;
}

// The length of a curve between two parameters, to 1e-10 (without a
// tolerance the length of a whole ellipse 30 x 15 came out 0.13 % long).
double length_of(const occ::handle<Geom_Curve>& curve, double first, double last) {
  const GeomAdaptor_Curve adaptor(curve, first, last);
  return GCPnts_AbscissaPoint::Length(adaptor, first, last, 1.0e-10);
}

// A web's wall of F7 along `curve` from `first` to `last`, its curve named
// `key`, 2 thick Symmetric, from its curve 10 up: at points along it,
// halfway up, each side lies 1 from the curve within 1e-6 (mitcad#2364).
void check_wall(const Shape& web, const occ::handle<Geom_Curve>& curve, double first, double last,
                const std::string& key) {
  for (int i = 1; i < 10; ++i) {
    const gp_Pnt point = curve->Value(first + (last - first) * i / 10.0).Translated(gp_Vec(0, 0, 5));
    CHECK(std::abs(distance_to(web, "F7:wall1(" + key + ")", point) - 1.0) <= 1e-6);
    CHECK(std::abs(distance_to(web, "F7:wall2(" + key + ")", point) - 1.0) <= 1e-6);
  }
}

// Webs along every kind of curve (mitcad#2364), each 2 thick Symmetric and
// 10 deep on a 100 x 100 x 5 plate: a circle and an ellipse as rings (no
// tips, their middles open), an elliptical arc, an open spline, a closed
// spline (a ring) and a conic, each a wall whose sides lie 1 from its curve
// within 1e-6 and whose volume is its length x 2 x 10, joined to the plate
// in one body; a spline with a corner mitred there as an L of two lines; a
// wall too thick for an ellipse's tight bend refused in words; Extend Ends
// continuing an elliptical arc's end along its tangent to a wall; and a grid
// of lines, a circle and a spline crossing each other, one body.
void test_web_curves() {
  const ShapePtr plate = extrude("F2", {rectangle(1, 0, 0, 100, 100)}, 0, 5);
  RibSpec spec;
  spec.feature = "F7";
  spec.web = true;
  spec.frame = xy_at(5);
  spec.thickness = 2;
  spec.depth = 10.0;
  spec.bodies = {plate};
  const auto joined_once = [&](const ShapePtr& web) {
    CHECK(BRepCheck_Analyzer(web->occt()).IsValid());
    const BooleanResult joined = boolean(BooleanOp::Join, {plate.get()}, *web);
    CHECK(joined.pieces.size() == 1);
    CHECK(joined.pieces.size() != 1 || BRepCheck_Analyzer(joined.pieces.front().shape->occt()).IsValid());
  };
  const auto no_tips = [](const Shape& web, const std::string& key) {
    return web.find_faces("F7:tip0(" + key + ")").empty() && web.find_faces("F7:tip1(" + key + ")").empty();
  };
  const gp_Ax2 axes(gp_Pnt(50, 50, 5), gp::DZ(), gp::DX());

  // A circle of radius 20: a ring, 2 pi 20 x 2 x 10.
  spec.chains = {{{"c1", arc3(gp_Pnt(50, 50, 5), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), 20, 0, 2 * kPi)}}};
  const ShapePtr ring = rib(spec);
  CHECK(solids(*ring).size() == 1);
  CHECK_NEAR(volume(*ring), 2 * kPi * 20 * 2 * 10);
  CHECK(no_tips(*ring, "c1") && faces_named(*ring, "F7:wall1(c1)") == 1 && faces_named(*ring, "F7:wall2(c1)") == 1);
  CHECK(!inside(*ring, gp_Pnt(50, 50, 10)) && inside(*ring, gp_Pnt(70, 50, 10)));
  check_wall(*ring, new Geom_Circle(axes, 20), 0, 2 * kPi, "c1");
  joined_once(ring);
  // Side 1, to the left of the counter-clockwise circle: inside it.
  spec.location = ThicknessLocation::Side1;
  CHECK_NEAR(volume(*rib(spec)), kPi * (400 - 324) * 10);
  spec.location = ThicknessLocation::Symmetric;
  // Up to a roof at z = 25..30: 20 high.
  const ShapePtr roof = extrude("F4", {rectangle(9, 0, 0, 100, 100)}, 25, 30);
  spec.depth.reset();
  spec.bodies = {plate, roof};
  CHECK_NEAR(volume(*rib(spec)), 2 * kPi * 20 * 2 * 20);
  spec.depth = 10.0;
  spec.bodies = {plate};

  // An ellipse 30 x 15: a ring along its whole length.
  const occ::handle<Geom_Curve> oval_curve = new Geom_Ellipse(axes, 30, 15);
  spec.chains = {{{"c2", ellipse3(gp_Pnt(50, 50, 5), 30, 15)}}};
  const ShapePtr oval = rib(spec);
  CHECK(solids(*oval).size() == 1 && no_tips(*oval, "c2"));
  CHECK(!inside(*oval, gp_Pnt(50, 50, 10)) && inside(*oval, gp_Pnt(80, 50, 10)));
  CHECK_NEAR_TOL(volume(*oval), length_of(oval_curve, 0, 2 * kPi) * 2 * 10, 1e-6);
  check_wall(*oval, oval_curve, 0, 2 * kPi, "c2");
  joined_once(oval);

  // Its upper half: a wall with square ends.
  spec.chains = {{{"c3", ellipse3(gp_Pnt(50, 50, 5), 30, 15, 0, kPi)}}};
  const ShapePtr half = rib(spec);
  CHECK(solids(*half).size() == 1 && !no_tips(*half, "c3"));
  CHECK_NEAR_TOL(volume(*half), length_of(oval_curve, 0, kPi) * 2 * 10, 1e-6);
  check_wall(*half, oval_curve, 0, kPi, "c3");
  joined_once(half);

  // An open spline: a cubic S.
  NCollection_Array1<gp_Pnt> s_poles(1, 4);
  s_poles.SetValue(1, gp_Pnt(20, 20, 5));
  s_poles.SetValue(2, gp_Pnt(40, 80, 5));
  s_poles.SetValue(3, gp_Pnt(60, 20, 5));
  s_poles.SetValue(4, gp_Pnt(80, 80, 5));
  NCollection_Array1<double> ends(1, 2);
  ends.SetValue(1, 0.0);
  ends.SetValue(2, 1.0);
  NCollection_Array1<int> cubic(1, 2);
  cubic.SetValue(1, 4);
  cubic.SetValue(2, 4);
  const occ::handle<Geom_BSplineCurve> s_curve = new Geom_BSplineCurve(s_poles, ends, cubic, 3);
  spec.chains = {{{"c4", bspline3(s_curve)}}};
  const ShapePtr s_wall = rib(spec);
  CHECK(solids(*s_wall).size() == 1 && !no_tips(*s_wall, "c4"));
  CHECK_NEAR_TOL(volume(*s_wall), length_of(occ::handle<Geom_Curve>(s_curve), 0, 1) * 2 * 10, 1e-6);
  check_wall(*s_wall, occ::handle<Geom_Curve>(s_curve), 0, 1, "c4");
  joined_once(s_wall);

  // A closed spline through eight points round (50, 50): a ring.
  const occ::handle<NCollection_HArray1<gp_Pnt>> loop = new NCollection_HArray1<gp_Pnt>(1, 8);
  const double loop_points[8][2] = {{30, 30}, {50, 25}, {70, 30}, {75, 50}, {70, 70}, {50, 75}, {30, 70}, {25, 50}};
  for (int i = 0; i < 8; ++i) {
    loop->SetValue(i + 1, gp_Pnt(loop_points[i][0], loop_points[i][1], 5));
  }
  GeomAPI_Interpolate through(loop, true, 1e-9);
  through.Perform();
  CHECK(through.IsDone());
  if (through.IsDone()) {
    const occ::handle<Geom_BSplineCurve> closed = through.Curve();
    closed->SetNotPeriodic();
    spec.chains = {{{"c5", bspline3(closed)}}};
    const ShapePtr closed_ring = rib(spec);
    CHECK(solids(*closed_ring).size() == 1 && no_tips(*closed_ring, "c5"));
    CHECK(!inside(*closed_ring, gp_Pnt(50, 50, 10)));
    CHECK_NEAR_TOL(volume(*closed_ring),
                   length_of(occ::handle<Geom_Curve>(closed), closed->FirstParameter(), closed->LastParameter()) * 2 * 10, 1e-6);
    check_wall(*closed_ring, occ::handle<Geom_Curve>(closed), closed->FirstParameter(), closed->LastParameter(), "c5");
    joined_once(closed_ring);
  }

  // A conic: a rational quadratic from (20, 20) to (80, 20), its end
  // tangents meeting at (50, 60), rho 0.4.
  NCollection_Array1<gp_Pnt> c_poles(1, 3);
  c_poles.SetValue(1, gp_Pnt(20, 20, 5));
  c_poles.SetValue(2, gp_Pnt(50, 60, 5));
  c_poles.SetValue(3, gp_Pnt(80, 20, 5));
  NCollection_Array1<double> c_weights(1, 3);
  c_weights.SetValue(1, 1.0);
  c_weights.SetValue(2, 0.4 / 0.6);
  c_weights.SetValue(3, 1.0);
  NCollection_Array1<int> quadratic(1, 2);
  quadratic.SetValue(1, 3);
  quadratic.SetValue(2, 3);
  const occ::handle<Geom_BSplineCurve> c_curve = new Geom_BSplineCurve(c_poles, c_weights, ends, quadratic, 2);
  spec.chains = {{{"c6", bspline3(c_curve)}}};
  const ShapePtr arch = rib(spec);
  CHECK(solids(*arch).size() == 1);
  CHECK_NEAR_TOL(volume(*arch), length_of(occ::handle<Geom_Curve>(c_curve), 0, 1) * 2 * 10, 1e-6);
  check_wall(*arch, occ::handle<Geom_Curve>(c_curve), 0, 1, "c6");
  joined_once(arch);

  // A spline with a corner: an L of degree 1, (10, 10) - (40, 10) -
  // (40, 40), mitred there as two lines are, 2 x (31 + 29) / 2 per leg.
  NCollection_Array1<gp_Pnt> l_poles(1, 3);
  l_poles.SetValue(1, gp_Pnt(10, 10, 5));
  l_poles.SetValue(2, gp_Pnt(40, 10, 5));
  l_poles.SetValue(3, gp_Pnt(40, 40, 5));
  NCollection_Array1<double> l_knots(1, 3);
  l_knots.SetValue(1, 0.0);
  l_knots.SetValue(2, 1.0);
  l_knots.SetValue(3, 2.0);
  NCollection_Array1<int> l_mults(1, 3);
  l_mults.SetValue(1, 2);
  l_mults.SetValue(2, 1);
  l_mults.SetValue(3, 2);
  spec.chains = {{{"c7", bspline3(new Geom_BSplineCurve(l_poles, l_knots, l_mults, 1))}}};
  const ShapePtr corner = rib(spec);
  CHECK(solids(*corner).size() == 1);
  CHECK_NEAR(volume(*corner), 2 * 60.0 * 10);

  // Too thick for an ellipse 30 x 3, which bends with a radius of 0.3 at
  // its ends.
  spec.chains = {{{"c8", ellipse3(gp_Pnt(50, 50, 5), 30, 3)}}};
  CHECK(throws_with([&] { rib(spec); }, "the web is thicker than one of its curves allows"));

  // Extend Ends on an elliptical arc, a quarter of 20 x 10 about (40, 50)
  // from (40, 40), where it runs along +X, to (60, 50): on a plate with a
  // wall at x = 0..10, its start continues along -X to the wall, 30 x 2 x
  // 10; its end, running along +Y, meets nothing and stays, with a note.
  const ShapePtr side_wall = extrude("F3", {rectangle(5, 0, 0, 10, 100)}, 0, 25);
  const BooleanResult room = boolean(BooleanOp::Join, {plate.get()}, *side_wall);
  CHECK(room.pieces.size() == 1);
  if (room.pieces.size() == 1) {
    spec.bodies = {room.pieces.front().shape};
    spec.extend_ends = true;
    spec.chains = {{{"c9", ellipse3(gp_Pnt(40, 50, 5), 20, 10, -kPi / 2, 0)}}};
    const ShapePtr reached = rib(spec);
    CHECK(near(bounding_box(*reached).min.X(), 10, 1e-6));
    CHECK(reached->notes().size() == 1);
    const occ::handle<Geom_Curve> quarter = new Geom_Ellipse(gp_Ax2(gp_Pnt(40, 50, 5), gp::DZ(), gp::DX()), 20, 10);
    CHECK_NEAR_TOL(volume(*reached), length_of(quarter, -kPi / 2, 0) * 2 * 10 + 30.0 * 2 * 10, 1e-6);
    spec.extend_ends = false;
    spec.bodies = {plate};
  }

  // A grid: a square of four lines, a circle inside it, a spline and a line
  // across both: one body; the circle's wall 2 thick away from the others.
  spec.chains = {{{"c1", line3(gp_Pnt(20, 20, 5), gp_Pnt(80, 20, 5))}},
                 {{"c2", line3(gp_Pnt(80, 20, 5), gp_Pnt(80, 80, 5))}},
                 {{"c3", line3(gp_Pnt(80, 80, 5), gp_Pnt(20, 80, 5))}},
                 {{"c4", line3(gp_Pnt(20, 80, 5), gp_Pnt(20, 20, 5))}},
                 {{"c5", arc3(gp_Pnt(50, 50, 5), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), 25, 0, 2 * kPi)}},
                 {{"c6", bspline3(s_curve)}},
                 {{"c7", line3(gp_Pnt(50, 20, 5), gp_Pnt(50, 80, 5))}}};
  const ShapePtr grid = rib(spec);
  CHECK(solids(*grid).size() == 1);
  const double at = kPi / 4 + 0.1;
  const gp_Vec radial(std::cos(at), std::sin(at), 0);
  const gp_Pnt on_circle = gp_Pnt(50, 50, 10).Translated(radial * 25);
  CHECK(inside(*grid, on_circle.Translated(radial * 0.99)) && inside(*grid, on_circle.Translated(radial * -0.99)));
  CHECK(!inside(*grid, on_circle.Translated(radial * 1.01)) && !inside(*grid, on_circle.Translated(radial * -1.01)));
  joined_once(grid);

  // Two walls at 20 degrees (mitcad#1968): the outer mitre, 5.76 past the
  // corner, is cut off 3 past it (half the thickness and a thickness).
  RibSpec corner_web;
  corner_web.feature = "F7";
  corner_web.web = true;
  corner_web.thickness = 2;
  corner_web.depth = 10.0;
  const double turn = 20.0 * kPi / 180.0;
  corner_web.chains = {
      {{"c1", line3(gp_Pnt(0, 0, 0), gp_Pnt(30, 0, 0))}},
      {{"c2", line3(gp_Pnt(30, 0, 0), gp_Pnt(30 - 30 * std::cos(turn), 30 * std::sin(turn), 0))}}};
  const ShapePtr sharp = rib(corner_web);
  CHECK(solids(*sharp).size() == 1);
  CHECK(bounding_box(*sharp).max.X() > 32.9 && bounding_box(*sharp).max.X() < 33.2);
}

} // namespace

// A helix has the sides its straight sides along the axis sweep as
// cylinders (the sweep makes them B-splines within its tolerance;
// mitcad#235: a cut across a thread beside its root's cylinder removed
// almost nothing): in pieces on a body's cylinder, whole without one
// (mitcad#7894), the same solid, valid.
void test_helix_sides_on_cylinders_exact() {
  Frame xz;
  xz.x_axis = gp_Dir(1, 0, 0);
  xz.y_axis = gp_Dir(0, 0, 1);
  const auto cylinders = [](const Shape& shape) {
    int count = 0;
    for (TopExp_Explorer it(shape.occt(), TopAbs_FACE); it.More(); it.Next()) {
      count += BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_Cylinder ? 1 : 0;
    }
    return count;
  };
  // A thread on a nut's hole, its base (on the hole and outside it, 1 mm
  // from the axis) swept in pieces of a third of a turn.
  const ShapePtr nut = ring_body(5, 10, 0, 20);
  HelixSweepSpec spec;
  spec.feature = "F1";
  spec.frame = xz;
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  spec.pitch = 1.5;
  spec.revolutions = 6;
  spec.regions = {polygon({{5, 4}, {5.6, 4.5}, {5, 5}})};
  const ShapePtr one = helix_sweep(spec);
  spec.bodies = {nut};
  const ShapePtr pieces = helix_sweep(spec);
  CHECK(cylinders(*one) == 1);
  CHECK_NEAR_TOL(cylinders(*pieces), 18, 0.0);
  CHECK(BRepCheck_Analyzer(pieces->occt()).IsValid());
  CHECK_NEAR_TOL(precise_volume(*pieces), precise_volume(*one), 1e-6);
  // Two rectangles side by side out from the axis, turned as one profile: the
  // faces across the axis have the names of both rectangles' lines, so that a
  // reference saved to either finds its face.
  spec.bodies.clear();
  spec.pitch = 5;
  spec.revolutions = 2;
  spec.regions = {rectangle(1, 5, 0, 1, 2), rectangle(5, 6, 0, 2, 2)};
  const ShapePtr wide = helix_sweep(spec);
  CHECK(wide->face_count() == 6 && cylinders(*wide) == 2);
  CHECK_NEAR_TOL(precise_volume(*wide), 3 * 2 * 2 * kPi * 6.5 * 2, 1e-6);
  for (const int i : {0, 2}) {
    CHECK(wide->find_faces(side("F1", 1, i)).size() == 1);
    CHECK(wide->find_faces(side("F1", 1, i)) == wide->find_faces(side("F1", 5, i)));
  }
  CHECK(wide->find_faces(side("F1", 1, 3)).size() == 1 && wide->find_faces(side("F1", 5, 1)).size() == 1);
}

// A thread with touching turns cut into a blind bore and running out past
// its bottom into the material there, and a ring joined over its end
// (mitcad#235): the material inside the bore's cylinder beyond the bore
// stays whole, so that the ring fills the thread's end without a slot. The
// turns meet in one edge on that cylinder past the bottom too; the face
// merge after the intersection with the cylinder inside the bore went back
// and forth over the same seams there without end (OCCT port patch 0590).
void test_helix_slivers_within_the_bodies_faces() {
  struct Case {
    const char* what;
    double bore;     // the bore's radius
    double outer;    // the body's
    double bottom;   // the bore from z = 0 to its bottom, the body to twice that
    double start;    // the thread's base from z = start
    double pitch;    // as long as the base
    double depth;    // the thread's
    double turns;
    double ring_from; // the ring over the thread's end from z = ring_from to bottom + 5
    bool yz;         // the profile in the YZ plane, else XZ
    bool left;       // left-handed
  };
  const Case cases[] = {
      {"a nut", 5, 10, 10, 4, 1.5, 0.6, 6, 9, false, false},
      // The thread starting below the body and running out 2.6 mm past the
      // bore's bottom, the ring from the bottom up.
      {"a pipe's socket", 19.125, 23, 10, -2.1, 2.1, 2.1, 6, 10, false, false},
      {"a pipe's socket sketched on YZ", 19.125, 23, 10, -2.1, 2.1, 2.1, 6, 10, true, false},
      {"a left-handed thread in the socket", 19.125, 23, 10, -2.1, 2.1, 2.1, 6, 10, true, true},
      // The thread ending 0.3 mm past the bottom, the ring from below it.
      {"a short run-out", 8, 12, 10, 0.3, 1.25, 0.8, 7.6, 9.5, false, false},
  };
  for (const Case& c : cases) {
    // (mitcad#5644) A kernel error names the case and the step it ended,
    // and the other cases still run.
    const char* step = "the blind bore";
    try {
      Frame xz;
      xz.x_axis = c.yz ? gp_Dir(0, 1, 0) : gp_Dir(1, 0, 0);
      xz.y_axis = gp_Dir(0, 0, 1);
      const ShapePtr block = extrude("F1", {circle(1, 0, 0, c.outer)}, 0, 2 * c.bottom);
      const ShapePtr bore = extrude("F2", {circle(2, 0, 0, c.bore)}, 0, c.bottom);
      const BooleanResult blind = boolean(BooleanOp::Cut, {block.get()}, *bore);
      CHECK(blind.pieces.size() == 1);
      if (blind.pieces.size() != 1) {
        continue;
      }
      const ShapePtr body = blind.pieces.front().shape;
      HelixSweepSpec spec;
      spec.feature = "F3";
      spec.frame = xz;
      spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
      spec.pitch = c.pitch;
      spec.revolutions = c.turns;
      spec.left_handed = c.left;
      spec.regions = {polygon(
          {{c.bore, c.start}, {c.bore + c.depth, c.start + c.pitch / 2}, {c.bore, c.start + c.pitch}})};
      spec.bodies = {body};
      step = "the helix";
      const ShapePtr helix = helix_sweep(spec);
      CHECK(BRepCheck_Analyzer(helix->occt()).IsValid());
      step = "the thread's cut";
      const BooleanResult cut = boolean(BooleanOp::Cut, {body.get()}, *helix);
      CHECK(cut.pieces.size() == 1);
      if (cut.pieces.size() != 1) {
        continue;
      }
      const ShapePtr threaded = cut.pieces.front().shape;
      CHECK(detail::is_valid(threaded->occt()));
      // The material inside the bore's cylinder beyond its bottom.
      step = "the intersection with the bore's cylinder beyond its bottom";
      const ShapePtr core = extrude("F4", {circle(3, 0, 0, c.bore)}, c.bottom, 2 * c.bottom);
      const BooleanResult inside = boolean(BooleanOp::Intersect, {threaded.get()}, *core);
      CHECK(inside.pieces.size() == 1);
      if (inside.pieces.size() == 1) {
        const double volume = precise_volume(*inside.pieces.front().shape);
        if (!near(volume, kPi * c.bore * c.bore * c.bottom, 1e-8)) {
          std::fprintf(stderr, "helix slivers, %s: inside the bore's cylinder %.9g, expected %.9g\n", c.what,
                       volume, kPi * c.bore * c.bore * c.bottom);
          ++failures;
        }
      }
      // The ring over the thread's end fills it: the part from the bottom up
      // is whole.
      step = "the ring's join";
      const double ring_to = c.bottom + 5;
      const ShapePtr ring = ring_body(c.bore, c.outer, c.ring_from, ring_to);
      const BooleanResult joined = boolean(BooleanOp::Join, {threaded.get()}, *ring);
      CHECK(joined.pieces.size() == 1);
      if (joined.pieces.size() != 1) {
        continue;
      }
      CHECK(detail::is_valid(joined.pieces.front().shape->occt()));
      step = "the intersection with the ring's part";
      const ShapePtr top = extrude("F5", {circle(4, 0, 0, c.outer)}, c.bottom, ring_to);
      const BooleanResult filled = boolean(BooleanOp::Intersect, {joined.pieces.front().shape.get()}, *top);
      CHECK(filled.pieces.size() == 1);
      if (filled.pieces.size() == 1) {
        const double volume = precise_volume(*filled.pieces.front().shape);
        GProp_GProps area;
        BRepGProp::SurfaceProperties(filled.pieces.front().shape->occt(), area, 1.0e-8);
        const double r2 = c.outer * c.outer;
        const double side = 2 * kPi * c.outer * 5;
        if (!near(volume, kPi * r2 * 5, 1e-8) || !near(area.Mass(), 2 * kPi * r2 + side, 1e-8)) {
          std::fprintf(stderr, "helix slivers, %s: the ring's part %.9g mm3, %.9g mm2, expected %.9g, %.9g\n",
                       c.what, volume, area.Mass(), kPi * r2 * 5, 2 * kPi * r2 + side);
          ++failures;
        }
      }
    } catch (const std::exception& error) {
      std::fprintf(stderr, "helix slivers, %s: %s: %s\n", c.what, step, error.what());
      ++failures;
    }
  }
}

// A thread whose profile's side on the bore's cylinder is as long as the
// pitch has turns that meet in one edge there, as the bodies stored in files
// keep them (mitcad#235): no strip of the cylinder is left between the
// turns, and a rolling ball rounds that crest. The nut is cut through by a
// thread from below it to above it; the rounding of the crests within the
// nut removes the ball's analytic volume (the section of the material the
// ball cuts off at the crest, turned about the axis over the nut's height).
void test_helix_turns_meet_in_one_edge() {
  const double bore = 5;
  const double pitch = 1.5;
  const double depth = 0.6;
  const double height = 10;
  const double ball = 0.1;
  const ShapePtr nut = ring_body(bore, 10, 0, height);
  Frame xz;
  xz.x_axis = gp_Dir(1, 0, 0);
  xz.y_axis = gp_Dir(0, 0, 1);
  HelixSweepSpec spec;
  spec.feature = "F2";
  spec.frame = xz;
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  spec.pitch = pitch;
  spec.revolutions = 9;
  spec.regions = {polygon({{bore, -2}, {bore + depth, -2 + pitch / 2}, {bore, -2 + pitch}})};
  spec.bodies = {nut};
  const BooleanResult cut = boolean(BooleanOp::Cut, {nut.get()}, *helix_sweep(spec));
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const ShapePtr threaded = cut.pieces.front().shape;
  CHECK(detail::is_valid(threaded->occt()));
  // The thread takes a triangle of the section's material every pitch.
  const double removed = 0.5 * pitch * depth * 2 * kPi * (bore + depth / 3) * height / pitch;
  CHECK_NEAR_TOL(precise_volume(*threaded), precise_volume(*nut) - removed, 1e-6);
  // No face is left on the bore's cylinder, and the crests are edges
  // between the flanks (side(c1) below a turn, side(c2) above it).
  std::vector<std::string> crests;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(threaded->occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  for (TopExp_Explorer f(threaded->occt(), TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    CHECK(surface.GetType() != GeomAbs_Cylinder || std::abs(surface.Cylinder().Radius() - bore) > 1e-3);
  }
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    bool lower = false;
    bool upper = false;
    for (const TopoDS_Shape& face : faces_of(i)) {
      for (const std::string& name : threaded->names_of_face(face)) {
        lower = lower || name.rfind("F2:side(c1", 0) == 0;
        upper = upper || name.rfind("F2:side(c2", 0) == 0;
      }
    }
    BRepAdaptor_Curve curve(TopoDS::Edge(faces_of.FindKey(i)));
    const gp_Pnt middle = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2);
    if (lower && upper && std::abs(std::hypot(middle.X(), middle.Y()) - bore) < 1e-5) {
      if (const auto name = threaded->name_of_edge(faces_of.FindKey(i))) {
        crests.push_back(*name);
      }
    }
  }
  CHECK(!crests.empty());
  // The section the ball cuts off at the crest, x from the crest outwards
  // (the material between the flanks 2 x tan(half) wide, `half` the half
  // angle of its wedge from the radial direction): its moment about the axis.
  const double half = std::atan2(pitch / 2, depth);
  const double centre = ball / std::sin(half);
  const double tangent = ball / std::tan(half) * std::cos(half);
  double moment = 0;
  constexpr int kSteps = 200000;
  for (int k = 0; k < kSteps; ++k) {
    const double x = tangent * (k + 0.5) / kSteps;
    double width = 2 * x * std::tan(half);
    if (std::abs(centre - x) < ball) {
      width -= 2 * std::sqrt(ball * ball - (centre - x) * (centre - x));
    }
    moment += (bore + x) * width * tangent / kSteps;
  }
  try {
    const ShapePtr rounded = fillet("F3", *threaded, crests, ball);
    CHECK(detail::is_valid(rounded->occt()));
    // The ball rolls across the crest's helix, which leans 2.7 degrees from
    // the axial section: the axial section's rounding turned about the axis
    // is within a percent of it (0.4 %).
    const double expected = 2 * kPi * moment * height / pitch;
    const double change = precise_volume(*threaded) - precise_volume(*rounded);
    if (std::abs(change - expected) > 1e-2 * expected) {
      std::fprintf(stderr, "turns that meet: the crests' rounding removed %.9g, expected %.9g (%zu edges)\n", change,
                   expected, crests.size());
      ++failures;
    }
  } catch (const std::exception& error) {
    std::fprintf(stderr, "turns that meet: the crests' rounding failed: %s\n", error.what());
    ++failures;
  }
}

// The roots of a nut's thread rounded up to the nut's faces (mitcad#415):
// the thread runs from below the nut to above it, so each root's rounding
// ends where the nut's bottom and top cut it, and the two contacts of the
// rounding, on the flanks either side of the root, cross those planes far
// apart along the root (the thread's lead is 0.47 degrees). The walk past
// the root's end follows the flank's iso-line the root runs on (port patch
// 0742): before, it followed the guide's smooth extension, which leaves the
// root's helix within millimetres, the contacts swerved, and the result was
// invalid, its ends joined by vertices with tolerances of tens of
// millimetres (as the `.ipt` import's rounding of a thread's root running
// out past a bore's bottom left them). The rounding adds the section
// between the flanks and the ball turned about the axis over the nut's
// height, and each plane gains
// that section turned through the angle the root rises across it.
void test_thread_roots_rounded_up_to_the_nuts_faces() {
  const double bore = 19;
  const double pitch = 1;
  const double depth = 0.5;
  const double height = 10;
  const double ball = 0.3;
  const ShapePtr nut = ring_body(bore, bore + 10, 0, height);
  Frame xz;
  xz.x_axis = gp_Dir(1, 0, 0);
  xz.y_axis = gp_Dir(0, 0, 1);
  HelixSweepSpec spec;
  spec.feature = "F2";
  spec.frame = xz;
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  spec.pitch = pitch;
  spec.revolutions = (height + 4) / pitch;
  spec.regions = {polygon({{bore, -2}, {bore + depth, -2 + pitch / 2}, {bore, -2 + pitch}})};
  spec.bodies = {nut};
  const BooleanResult cut = boolean(BooleanOp::Cut, {nut.get()}, *helix_sweep(spec));
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const ShapePtr threaded = cut.pieces.front().shape;
  // The root: the edge between the flanks on the thread's outer radius.
  std::vector<std::string> roots;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(threaded->occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    BRepAdaptor_Curve curve(TopoDS::Edge(faces_of.FindKey(i)));
    const gp_Pnt middle = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2);
    if (faces_of(i).Extent() == 2 && std::abs(std::hypot(middle.X(), middle.Y()) - bore - depth) < 1e-5) {
      if (const auto name = threaded->name_of_edge(faces_of.FindKey(i))) {
        roots.push_back(*name);
      }
    }
  }
  CHECK(!roots.empty());
  // The section the ball fills at the root: between the flanks, whose
  // wedge has the half angle `half` from the radial direction, and the
  // ball; its moment about the axis (x inwards from the root).
  const double half = std::atan2(pitch / 2, depth);
  const double centre = ball / std::sin(half);
  const double tangent = ball / std::tan(half) * std::cos(half);
  double moment = 0;
  constexpr int kSteps = 200000;
  for (int k = 0; k < kSteps; ++k) {
    const double x = tangent * (k + 0.5) / kSteps;
    double width = 2 * x * std::tan(half);
    if (std::abs(centre - x) < ball) {
      width -= 2 * std::sqrt(ball * ball - (centre - x) * (centre - x));
    }
    moment += (bore + depth - x) * width * tangent / kSteps;
  }
  const auto plane_area = [](const Shape& shape, double z) {
    double sum = 0;
    for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More(); f.Next()) {
      const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
      if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() - z) < 1e-9) {
        GProp_GProps props;
        BRepGProp::SurfaceProperties(f.Current(), props);
        sum += props.Mass();
      }
    }
    return sum;
  };
  try {
    const ShapePtr rounded = fillet("F3", *threaded, roots, ball);
    CHECK(detail::is_valid(rounded->occt()));
    double largest = 0;
    for (TopExp_Explorer v(rounded->occt(), TopAbs_VERTEX); v.More(); v.Next()) {
      largest = std::max(largest, BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
    }
    CHECK(largest < 1e-3);
    const double expected = 2 * kPi * moment * height / pitch;
    const double change = precise_volume(*rounded) - precise_volume(*threaded);
    if (std::abs(change - expected) > 1e-2 * expected) {
      std::fprintf(stderr, "thread roots: the rounding added %.9g, expected %.9g (%zu edges)\n", change, expected,
                   roots.size());
      ++failures;
    }
    // Each plane gains what the ball fills of the root's groove there: the
    // section turned through the angle the root rises across it, its area
    // 2 pi moment / pitch.
    for (const double z : {0.0, height}) {
      const double gain = plane_area(*rounded, z) - plane_area(*threaded, z);
      const double section = 2 * kPi * moment / pitch;
      if (std::abs(gain - section) > 1e-2 * section) {
        std::fprintf(stderr, "thread roots: the plane at z = %g gained %.6g, expected %.6g\n", z, gain, section);
        ++failures;
      }
    }
  } catch (const std::exception& error) {
    std::fprintf(stderr, "thread roots: the rounding failed: %s\n", error.what());
    ++failures;
  }
}

// A thread's crest rounded down to its run-out (mitcad#422): a post of
// radius 22 has a groove of pitch 1.5 cut up through its top (2.5 turns
// from 1.5 radians round, so that the cut below lies away from the
// cylinder's seam), its flanks sloping 1 in 2, and the groove runs out at
// its start along a straight cut, its profile carried on level along the
// tangent backwards, so that the run-out's lower flank is the plane
// tangent to the groove's lower flank along the start profile. The lower
// crest (the edge between the post's cylinder and the lower flank) is
// rounded with 0.15 from the top down to the run-out, where its edge runs
// on tangentially into the run-out's crest, which is not rounded. Near the
// start the plane only touches the rounding; a turn back, where the crest
// rises out of it again (331 degrees up), it cuts the rounding across. The
// rounding ends at that cut, as the `.ipt` files' history stores such a
// rounding (port patch 0790): a small face on the plane closes it there,
// and the crest stays sharp from there down to the run-out. Before, the
// corner at the run-out failed (the plane does not cut the rounding there).
void test_thread_crest_rounded_down_to_a_run_out() {
  const double radius = 22;
  const double pitch = 1.5;
  const double ball = 0.15;
  const double start = 1.5; // the groove's start angle
  const ShapePtr post = ring_body(0, radius, -3, 3.6);
  Frame xz;
  xz.x_axis = gp_Dir(std::cos(start), std::sin(start), 0);
  xz.y_axis = gp_Dir(0, 0, 1);
  const Region groove = polygon({{radius + 0.5, 0}, {radius - 0.9, 0.7}, {radius + 0.5, 1.4}});
  HelixSweepSpec spec;
  spec.feature = "F2";
  spec.frame = xz;
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  spec.pitch = pitch;
  spec.revolutions = 2.5;
  spec.regions = {groove};
  spec.bodies = {post};
  const BooleanResult threaded = boolean(BooleanOp::Cut, {post.get()}, *helix_sweep(spec));
  CHECK(threaded.pieces.size() == 1);
  if (threaded.pieces.size() != 1) {
    return;
  }
  ExtrudeSpec run_out;
  run_out.feature = "F3";
  run_out.frame = xz;
  run_out.regions = {groove};
  run_out.direction = gp_Dir(std::sin(start), -std::cos(start), 0);
  run_out.start = 0;
  run_out.end = 8;
  const BooleanResult cut = boolean(BooleanOp::Cut, {threaded.pieces.front().shape.get()}, *extrude(run_out));
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = cut.pieces.front().shape;
  // The lower crest: on the cylinder, at the height the lower flank (from
  // z = 0 at radius 22.5 up by 1 in 2) meets it, risen by the pitch a turn.
  const double crest0 = 0.25;
  const auto on_crest = [&](const gp_Pnt& p) {
    if (std::abs(std::hypot(p.X(), p.Y()) - radius) > 1e-4) {
      return false;
    }
    const double turns = (std::atan2(p.Y(), p.X()) - start) / (2 * kPi);
    const double k = std::round((p.Z() - crest0) / pitch - turns);
    return std::abs(p.Z() - crest0 - pitch * (turns + k)) < 1e-4;
  };
  const auto along_crest = [&](const TopoDS_Edge& edge) {
    const BRepAdaptor_Curve curve(edge);
    for (int k = 0; k <= 4; ++k) {
      if (!on_crest(curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 4))) {
        return false;
      }
    }
    return true;
  };
  // The edges on the post's cylinder and the faces of a body, for the case that
  // this fails: how far each edge lies from the lower crest's helix.
  const auto tell = [&](const char* what, const Shape& shape) {
    for (int i = 0; i < shape.edge_count(); ++i) {
      const BRepAdaptor_Curve curve(shape.edge(i));
      const double first = curve.FirstParameter();
      const double last = curve.LastParameter();
      const gp_Pnt middle = curve.Value(0.5 * (first + last));
      if (std::abs(std::hypot(middle.X(), middle.Y()) - radius) > 0.2) {
        continue;
      }
      double off = 0;
      for (int k = 0; k <= 100; ++k) {
        const gp_Pnt p = curve.Value(first + (last - first) * k / 100);
        const double turns = (std::atan2(p.Y(), p.X()) - start) / (2 * kPi);
        off = std::max(off, std::hypot(std::hypot(p.X(), p.Y()) - radius,
                                       std::remainder(p.Z() - crest0 - pitch * turns, pitch)));
      }
      const gp_Pnt a = curve.Value(first);
      const gp_Pnt b = curve.Value(last);
      GProp_GProps props;
      BRepGProp::LinearProperties(shape.edge(i), props);
      std::fprintf(stderr,
                   "crest to a run-out, %s: edge %s, type %d, (%.4f, %.4f, %.4f) to (%.4f, %.4f, %.4f), length %.4f, "
                   "tolerance %.2g, off the crest %.3g%s\n",
                   what, shape.edge_name(i).c_str(), static_cast<int>(curve.GetType()), a.X(), a.Y(), a.Z(), b.X(), b.Y(),
                   b.Z(), props.Mass(), BRep_Tool::Tolerance(shape.edge(i)), off,
                   along_crest(shape.edge(i)) ? ", the crest" : "");
    }
    for (int i = 0; i < shape.face_count(); ++i) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(shape.face(i), props);
      const gp_Pnt c = props.CentreOfMass();
      std::string names;
      for (const std::string& name : shape.face_names(i)) {
        names += " " + name;
      }
      std::fprintf(stderr, "crest to a run-out, %s: face%s, type %d, area %.5f, about (%.4f, %.4f, %.4f)\n", what,
                   names.c_str(), static_cast<int>(BRepAdaptor_Surface(shape.face(i)).GetType()), props.Mass(), c.X(),
                   c.Y(), c.Z());
    }
    for (const std::string& info : shape.infos()) {
      std::fprintf(stderr, "crest to a run-out, %s: info: %s\n", what, info.c_str());
    }
  };
  std::vector<std::string> crest;
  for (int i = 0; i < body->edge_count(); ++i) {
    if (along_crest(body->edge(i))) {
      if (const auto name = body->name_of_edge(body->edge(i))) {
        crest.push_back(*name);
      }
    }
  }
  CHECK(!crest.empty());
  // Where the run-out's lower flank, the plane through the start's crest
  // point along the tangent there rising 1 in 2 inwards, cuts the crest a
  // turn back: at the angle phi before the start where the crest, 2 pi -
  // phi up the helix, comes back to the plane's height on the cylinder.
  double phi = 0.5;
  for (int it = 0; it < 100; ++it) {
    const double f = pitch * (2 * kPi - phi) / (2 * kPi) - 0.5 * radius * (1 - std::cos(phi));
    const double df = -pitch / (2 * kPi) - 0.5 * radius * std::sin(phi);
    phi -= f / df;
  }
  const double sharp = radius * (2 * kPi - phi); // the crest left sharp, nearly
  const int failures_before = failures;
  try {
    const ShapePtr rounded = fillet("F4", *body, crest, ball);
    CHECK(detail::is_valid(rounded->occt()));
    // A small face on the run-out's plane where the cut is.
    const gp_Pnt q(radius * std::cos(start - phi), radius * std::sin(start - phi),
                   crest0 + pitch * (2 * kPi - phi) / (2 * kPi));
    // (Across the flank line at the start, rising 1 in 2 inwards.)
    const gp_Dir plane_normal(0.5 * std::cos(start), 0.5 * std::sin(start), 1);
    int caps = 0;
    for (TopExp_Explorer f(rounded->occt(), TopAbs_FACE); f.More(); f.Next()) {
      const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
      if (surface.GetType() != GeomAbs_Plane || !surface.Plane().Axis().Direction().IsParallel(plane_normal, 1e-6)) {
        continue;
      }
      GProp_GProps props;
      BRepGProp::SurfaceProperties(f.Current(), props);
      if (props.Mass() < 0.05 && props.CentreOfMass().Distance(q) < 0.3) {
        ++caps;
      }
    }
    if (caps != 1) {
      std::fprintf(stderr, "crest to a run-out: %d small faces on the run-out's plane at the cut, expected 1\n", caps);
      ++failures;
    }
    // The crest left sharp from the run-out up to the cut.
    double left = 0;
    for (int i = 0; i < rounded->edge_count(); ++i) {
      const TopoDS_Edge& edge = rounded->edge(i);
      if (along_crest(edge)) {
        GProp_GProps props;
        BRepGProp::LinearProperties(edge, props);
        left += props.Mass();
      }
    }
    if (std::abs(left - sharp) > 0.01 * sharp) {
      std::fprintf(stderr, "crest to a run-out: %.6g of the crest left sharp, expected %.6g\n", left, sharp);
      ++failures;
    }
    if (failures != failures_before) {
      tell("the body", *body);
      tell("the result", *rounded);
      // The geometry kernel's rounding alone, traced (W-384): whether the fault is
      // the kernel's or lies in what is done round it.
#ifndef _WIN32
      setenv("MITCAD_TRACE_FILLET_WALK", "1", 1);
#endif
      const Shape own(BRepBuilderAPI_Copy(body->occt()).Shape());
      BRepFilletAPI_MakeFillet maker(own.occt());
      NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
      for (int i = 0; i < own.edge_count(); ++i) {
        if (along_crest(own.edge(i))) {
          selected.Add(own.edge(i));
        }
      }
      maker.StopChainsAtTurns(selected);
      for (NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>::Iterator it(selected); it.More(); it.Next()) {
        if (maker.Contour(TopoDS::Edge(it.Key())) == 0) {
          maker.Add(ball, TopoDS::Edge(it.Key()));
        }
      }
      maker.Build();
#ifndef _WIN32
      unsetenv("MITCAD_TRACE_FILLET_WALK");
#endif
      double kernel_left = 0;
      int kernel_faces = 0;
      if (maker.IsDone()) {
        const Shape made(maker.Shape());
        kernel_faces = made.face_count();
        for (int i = 0; i < made.edge_count(); ++i) {
          if (along_crest(made.edge(i))) {
            GProp_GProps props;
            BRepGProp::LinearProperties(made.edge(i), props);
            kernel_left += props.Mass();
          }
        }
      }
      std::fprintf(stderr, "crest to a run-out, the kernel alone: %d edges, %d contours, %s, %d faces, %.6g left sharp\n",
                   static_cast<int>(selected.Extent()), maker.NbContours(), maker.IsDone() ? "built" : "not built",
                   kernel_faces, kernel_left);
    }
  } catch (const std::exception& error) {
    std::fprintf(stderr, "crest to a run-out: the rounding failed: %s\n", error.what());
    ++failures;
  }
}

// A fixed binormal (mitcad#397): a 20 x 2 profile, its 20 level, swept
// along a quarter of a circle of radius 50 in a plane tilted 20 degrees
// about X (a sloped arc, rising from (50, 0, 0) to its top, where it runs
// along -X). With the binormal up the profile stays level, so the end cap
// stands 2 high; keeping its angle to the arc's plane it is tilted there
// by 20 degrees. Either way the volume is the area times the length.
void test_fixed_binormal() {
  const double tilt = kPi / 9;
  const gp_Dir normal(0, -std::sin(tilt), std::cos(tilt));
  const gp_Dir ahead(0, std::cos(tilt), std::sin(tilt));
  SweepSpec spec;
  spec.feature = "F5";
  spec.frame.origin = gp_Pnt(50, 0, 0);
  spec.frame.x_axis = gp_Dir(1, 0, 0);
  spec.frame.y_axis = ahead.Crossed(gp_Dir(1, 0, 0));
  spec.regions = {rectangle(1, -10, -1, 20, 2)};
  spec.path = {{"c1", arc3(gp_Pnt(0, 0, 0), normal, gp_Dir(1, 0, 0), 50, 0, kPi / 2)}};
  const auto cap_height = [](const Shape& shape) {
    const std::vector<int> caps = shape.find_faces(end_cap("F5", 1));
    if (caps.size() != 1) {
      return -1.0;
    }
    const BoundingBox box = bounding_box(Shape(shape.face(caps.front())));
    return box.max.Z() - box.min.Z();
  };
  const ShapePtr tilted = sweep(spec);
  CHECK_NEAR_TOL(precise_volume(*tilted), 40 * 50 * kPi / 2, 1e-6);
  CHECK(near(cap_height(*tilted), 20 * std::sin(tilt) + 2 * std::cos(tilt), 1e-6));
  spec.binormal = gp_Dir(0, 0, 1);
  const ShapePtr level = sweep(spec);
  CHECK_NEAR_TOL(precise_volume(*level), 40 * 50 * kPi / 2, 1e-6);
  CHECK_NEAR_TOL(cap_height(*level), 2, 1e-6);
  CHECK(faces_named(*level, start_cap("F5", 1)) == 1 && faces_named(*level, side("F5", 1, 0)) == 1);
  // A sloped line before the arc, on into it.
  SweepSpec longer = spec;
  const gp_Pnt before = gp_Pnt(50, 0, 0).Translated(gp_Vec(ahead) * -30);
  longer.frame.origin = before;
  longer.path.insert(longer.path.begin(), {"c2", line3(before, gp_Pnt(50, 0, 0))});
  const ShapePtr on = sweep(longer);
  CHECK_NEAR_TOL(precise_volume(*on), 40 * (30 + 50 * kPi / 2), 1e-6);
  CHECK_NEAR_TOL(cap_height(*on), 2, 1e-6);
  // Not round a corner (the frames on either side do not meet in a mitre).
  SweepSpec corner = longer;
  corner.path.back() = {"c1", line3(gp_Pnt(50, 0, 0), gp_Pnt(20, 0, 0))};
  CHECK(throws_with([&] { sweep(corner); }, "unsupported: a fixed binormal along a path with corners"));
  // Not with a twist, nor along a path that runs along the binormal.
  spec.twist = 0.5;
  CHECK(throws_with([&] { sweep(spec); }, "unsupported: a fixed binormal"));
  spec.twist = 0;
  spec.binormal = ahead;
  spec.path = {{"c1", line3(gp_Pnt(50, 0, 0), gp_Pnt(50, 0, 0).Translated(gp_Vec(ahead) * 30))}};
  CHECK(throws_with([&] { sweep(spec); }, "runs along the sweep's binormal"));
}

// Frenet, auxiliary and constant binormal frames (mitcad#539). Along the sloped arc of
// test_fixed_binormal the Frenet frame turns the profile with the arc, as
// the default frame does there: the end cap stands tilted by the arc's 20
// degrees. Along one turn of a helix of radius 10 and pitch 5 the Frenet
// frame makes the screw motion, so the end cap is the profile 5 up; the
// default frame, which turns as little as it can, would leave it 28.6
// degrees behind. Along a straight path of 50 a curve 10 above it crossing
// from y = 10 to y = -10 turns a profile 8 high and 2 wide a quarter turn about
// the path (the direction from the path to the curve turns from 45 degrees
// on one side to 45 on the other), by the plane rule and by the fraction
// rule alike: the end cap is 8 wide and 2 high. Every section is the
// profile, so the volume is its area times the length.
void test_sweep_frames() {
  const double tilt = kPi / 9;
  const gp_Dir normal(0, -std::sin(tilt), std::cos(tilt));
  const gp_Dir ahead(0, std::cos(tilt), std::sin(tilt));
  const auto cap_box = [](const Shape& shape) {
    const std::vector<int> caps = shape.find_faces(end_cap("F5", 1));
    CHECK(caps.size() == 1);
    return caps.size() == 1 ? bounding_box(Shape(shape.face(caps.front()))) : bounding_box(shape);
  };
  SweepSpec arc;
  arc.feature = "F5";
  arc.frame.origin = gp_Pnt(50, 0, 0);
  arc.frame.x_axis = gp_Dir(1, 0, 0);
  arc.frame.y_axis = ahead.Crossed(gp_Dir(1, 0, 0));
  arc.regions = {rectangle(1, -10, -1, 20, 2)};
  arc.path = {{"c1", arc3(gp_Pnt(0, 0, 0), normal, gp_Dir(1, 0, 0), 50, 0, kPi / 2)}};
  arc.frenet = true;
  const ShapePtr frenet = sweep(arc);
  CHECK_NEAR_TOL(precise_volume(*frenet), 40 * 50 * kPi / 2, 1e-5);
  const BoundingBox tilted = cap_box(*frenet);
  CHECK_NEAR_TOL(tilted.max.Z() - tilted.min.Z(), 20 * std::sin(tilt) + 2 * std::cos(tilt), 1e-5);
  CHECK(faces_named(*frenet, start_cap("F5", 1)) == 1 && faces_named(*frenet, side("F5", 1, 0)) == 1);

  // A 2 x 1 rectangle about the helix's start (10, 0, 0) in the XZ plane:
  // V = A 2 pi R.
  SweepSpec screw;
  screw.feature = "F5";
  screw.frame.x_axis = gp_Dir(1, 0, 0);
  screw.frame.y_axis = gp_Dir(0, 0, 1);
  screw.regions = {rectangle(1, 9, -0.5, 2, 1)};
  screw.path = {{"c1", helix3(10, 5, 1)}};
  screw.frenet = true;
  const ShapePtr turn = sweep(screw);
  CHECK_NEAR_TOL(precise_volume(*turn), 2 * 2 * kPi * 10, 1e-4);
  const BoundingBox raised = cap_box(*turn);
  std::printf("Frenet frame along a helix: end cap (%.6f, %.6f, %.6f) to (%.6f, %.6f, %.6f)\n",
              raised.min.X(), raised.min.Y(), raised.min.Z(), raised.max.X(), raised.max.Y(),
              raised.max.Z());
  CHECK(raised.min.Distance(gp_Pnt(9, 0, 4.5)) < 1e-2);
  CHECK(raised.max.Distance(gp_Pnt(11, 0, 5.5)) < 1e-2);

  SweepSpec turned = circle_sweep(line_path(0, 50), 1);
  turned.regions = {rectangle(1, -4, -1, 8, 2)};
  turned.auxiliary = {{"c9", line3(gp_Pnt(0, 10, 10), gp_Pnt(50, -10, 10))}};
  for (const bool curvilinear : {false, true}) {
    turned.curvilinear = curvilinear;
    const ShapePtr shape = sweep(turned);
    // (The curvilinear rule's bar held 784.9 before the OCCT port's patch
    // 1030: its surfaces bent between the sections.)
    CHECK_NEAR_TOL(precise_volume(*shape), 16 * 50, 1e-7);
    const BoundingBox box = cap_box(*shape);
    CHECK_NEAR_TOL(box.max.Y() - box.min.Y(), 8, 1e-6);
    CHECK_NEAR_TOL(box.max.Z() - box.min.Z(), 2, 1e-6);
    CHECK(faces_named(*shape, start_cap("F5", 1)) == 1 && faces_named(*shape, side("F5", 1, 0)) == 1);
  }
  // A constant binormal: along the arc's axis the frame is the arc's own,
  // as Frenet's; leaning 30 degrees from it towards the arc's start, (0,
  // sin 50, cos 50), the band turns only about it. That band is the one the
  // reference model pd_pipe_modes sweeps (its Binormal in the pipe's own
  // placement): the pipe stored in its file holds 2531.05987 mm³.
  arc.frenet = false;
  arc.constant_binormal = normal;
  CHECK_NEAR_TOL(precise_volume(*sweep(arc)), 40 * 50 * kPi / 2, 1e-6);
  arc.constant_binormal = gp_Dir(0, std::sin(5 * kPi / 18), std::cos(5 * kPi / 18));
  const ShapePtr leaning = sweep(arc);
  CHECK_NEAR_TOL(precise_volume(*leaning), 2531.059870978739, 1e-6);
  CHECK(faces_named(*leaning, end_cap("F5", 1)) == 1 && edge_names_unique(*leaning));
  arc.frenet = true;
  CHECK(throws_with([&] { sweep(arc); }, "not both"));
  // One frame at a time, and not with a twist or the parallel orientation.
  turned.frenet = true;
  CHECK(throws_with([&] { sweep(turned); }, "not both"));
  turned.frenet = false;
  turned.twist = 0.5;
  CHECK(throws_with([&] { sweep(turned); }, "unsupported: a Frenet or auxiliary frame"));
  turned.twist = 0;
  turned.orientation = SweepOrientation::Parallel;
  CHECK(throws_with([&] { sweep(turned); }, "unsupported: a Frenet or auxiliary frame"));
}

// A planar body face as a sweep's profile (mitcad#543): the 10 x 10 top of
// a 10 x 10 x 5 block swept 20 up from its centre, and a quarter of a
// circle of radius 30 round (Pappus: the face's area times the length its
// centre runs); the block stays as it is, its edges name the sides.
void test_face_sweep() {
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 10, 10)}, 0, 5);
  SweepSpec spec;
  spec.feature = "F5";
  spec.profile_body = block;
  spec.profile_face = end_cap("F2", 1);
  spec.profile_key = end_cap("F2", 1);
  spec.path = {{"c1", line3(gp_Pnt(5, 5, 5), gp_Pnt(5, 5, 25))}};
  const ShapePtr up = sweep(spec);
  CHECK_NEAR(precise_volume(*up), 100 * 20);
  CHECK_NEAR(precise_volume(*block), 500);
  const std::string start = face_name("F5", "start", end_cap("F2", 1));
  const std::string end = face_name("F5", "end", end_cap("F2", 1));
  CHECK(faces_named(*up, start) == 1 && faces_named(*up, end) == 1);
  CHECK(up->face_count() == 6 && edge_names_unique(*up));
  const std::vector<int> top = up->find_faces(end);
  CHECK(top.size() == 1 && near(bounding_box(Shape(up->face(top.front()))).min.Z(), 25, 1e-9));
  // Round a quarter of a circle about the line x = 35, y = 5 in z (the
  // face's centre 30 from it), in the XZ plane through it.
  spec.path = {{"c1", arc3(gp_Pnt(35, 5, 5), gp_Dir(0, -1, 0), gp_Dir(-1, 0, 0), 30, 0, kPi / 2)}};
  CHECK_NEAR_TOL(precise_volume(*sweep(spec)), 100 * 30 * kPi / 2, 1e-6);
  // Not with a twist, nor of a face the body does not have.
  spec.twist = 0.5;
  CHECK(throws_with([&] { sweep(spec); }, "unsupported: a sweep of a body face"));
  spec.twist = 0;
  spec.profile_face = face_name("F2", "end", "r{c9}");
  CHECK(throws_with([&] { sweep(spec); }, "has no face"));
}

// A parallel loft along a centre line (mitcad#547): two level circles of
// radius 5, at the start and the end of an eighth of a circle of radius 30
// rising from the origin in the XZ plane, only move along it: every level
// slice is the circle, so the volume is its area times the rise, and the end
// cap stays level (at right angles the arc would tilt it by 45 degrees).
void test_parallel_loft() {
  const double rise = 30 * std::sin(kPi / 4);
  LoftSpec spec;
  spec.feature = "F5";
  LoftSection low;
  low.frame = xy_at(0);
  low.region = circle(1, 0, 0, 5);
  LoftSection high = low;
  high.frame.origin = gp_Pnt(30 - 30 * std::cos(kPi / 4), 0, rise);
  spec.sections = {low, high};
  spec.centerline = {{"c1", arc3(gp_Pnt(30, 0, 0), gp_Dir(0, 1, 0), gp_Dir(-1, 0, 0), 30, 0, kPi / 4)}};
  spec.parallel = true;
  const ShapePtr level = loft(spec);
  CHECK_NEAR_TOL(precise_volume(*level), kPi * 25 * rise, 1e-5);
  const std::vector<int> caps = level->find_faces("F5:end(r{c1})");
  CHECK(caps.size() == 1);
  if (caps.size() == 1) {
    const BoundingBox box = bounding_box(Shape(level->face(caps.front())));
    CHECK(box.max.Z() - box.min.Z() < 1e-6);
  }
  CHECK(faces_named(*level, "F5:start(r{c1})") == 1 && faces_named(*level, "F5:side(c1)") == 1);
  // Not with a frame, nor without a centre line.
  spec.frenet = true;
  CHECK(throws_with([&] { loft(spec); }, "takes no frame"));
  spec.frenet = false;
  spec.centerline.clear();
  CHECK(throws_with([&] { loft(spec); }, "it needs one"));
}

// A sweep's Taper Angle (mitcad#4681, a report of a circle swept along a
// sketched line failing with any taper): a circle swept with +5 and -5
// degrees along one line, a line and a tangent arc, and two lines meeting
// at a corner (each run tapered on from the last, the corner mitred), the
// profile at an end and in the middle of the path; the refusals in words.
void test_sweep_tapers() {
  const double five = 5.0 * kPi / 180.0;
  const double t = std::tan(five);
  // A frustum's volume: radius r0 to r1 over the length.
  const auto frustum = [](double length, double r0, double r1) {
    return kPi * length / 3.0 * (r0 * r0 + r0 * r1 + r1 * r1);
  };
  const auto sound = [](const ShapePtr& shape) {
    return shape && solids(*shape).size() == 1 && BRepCheck_Analyzer(shape->occt()).IsValid();
  };
  const auto caps_once = [](const ShapePtr& shape) {
    return faces_named(*shape, "F5:start(r{c1})") == 1 && faces_named(*shape, "F5:end(r{c1})") == 1;
  };
  for (const double way : {1.0, -1.0}) {
    // One line, the profile at its start and at its end: a frustum.
    SweepSpec line = circle_sweep(line_path(0, 50), 5);
    line.taper = way * five;
    const ShapePtr cone = sweep(line);
    CHECK(sound(cone) && caps_once(cone));
    CHECK_NEAR_TOL(precise_volume(*cone), frustum(50, 5, 5 + way * 50 * t), 1e-5);
    CHECK(near(face_min_x(*cone, "F5:end(r{c1})"), 50, 1e-6));
    SweepSpec back = circle_sweep(line_path(-50, 0), 5);
    back.taper = way * five;
    const ShapePtr back_cone = sweep(back);
    CHECK(sound(back_cone) && caps_once(back_cone));
    CHECK_NEAR_TOL(precise_volume(*back_cone), frustum(50, 5, 5 + way * 50 * t), 1e-5);
    // The profile in the middle: a frustum each way from it, its caps
    // start beyond the profile and end before it.
    SweepSpec middle = circle_sweep(line_path(-20, 30), 5);
    middle.taper = way * five;
    const ShapePtr both = sweep(middle);
    CHECK(sound(both) && caps_once(both));
    CHECK_NEAR_TOL(precise_volume(*both), frustum(20, 5, 5 + way * 20 * t) + frustum(30, 5, 5 + way * 30 * t),
                   1e-5);
    CHECK(near(face_min_x(*both, "F5:start(r{c1})"), 30, 1e-6));
    CHECK(near(face_min_x(*both, "F5:end(r{c1})"), -20, 1e-6));

    // A line and a tangent arc of radius 20: V = pi int (8 + s t)^2 ds.
    const Path smooth = {{"c1", line3(gp_Pnt(0, 0, 0), gp_Pnt(40, 0, 0))},
                         {"c2", arc3(gp_Pnt(40, 20, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), 20, -kPi / 2, 0)}};
    SweepSpec arc = circle_sweep(smooth, 8);
    arc.taper = way * five;
    const ShapePtr bend = sweep(arc);
    const double length = 40 + 10 * kPi;
    const double slope = way * t;
    CHECK(sound(bend) && caps_once(bend));
    CHECK_NEAR_TOL(precise_volume(*bend), kPi * (std::pow(8 + slope * length, 3) - 512) / (3 * slope), 1e-4);

    // Two lines 40 long meeting square: each run a frustum, the second on
    // from where the first ends; the mitre adds about what the runs share
    // inside the corner (exactly that without a taper). A narrowing taper
    // from a larger circle, so that it stays open.
    const Path corner = {{"c1", line3(gp_Pnt(0, 0, 0), gp_Pnt(40, 0, 0))},
                         {"c2", line3(gp_Pnt(40, 0, 0), gp_Pnt(40, 40, 0))}};
    const double r0 = way > 0 ? 5 : 10;
    const double rc = r0 + slope * 40;
    const double r2 = rc + slope * 40;
    SweepSpec cornered = circle_sweep(corner, r0);
    cornered.taper = way * five;
    const ShapePtr elbow = sweep(cornered);
    CHECK(sound(elbow) && caps_once(elbow));
    const double elbow_volume = precise_volume(*elbow);
    CHECK_NEAR_TOL(elbow_volume, frustum(40, r0, rc) + frustum(40, rc, r2), 0.03);
    // The mitre is there, not a corner rounded over (less than 1 % of the
    // volume): a point 1.13 rc out from the corner.
    const gp_Pnt in_mitre(40 + 0.8 * rc, -0.8 * rc, 0);
    CHECK(inside(*elbow, in_mitre));
    // The end cap: the circle of radius r2 on y = 40, about x = 40.
    const std::vector<int> end = elbow->find_faces("F5:end(r{c1})");
    CHECK(end.size() == 1);
    if (end.size() == 1) {
      const BoundingBox box = bounding_box(Shape(elbow->face(end.front())));
      CHECK(near(box.min.Y(), 40, 1e-6) && near(box.max.Y(), 40, 1e-6));
      CHECK(near(box.min.X(), 40 - r2, 1e-4) && near(box.max.X(), 40 + r2, 1e-4));
    }
    CHECK(near(face_min_x(*elbow, "F5:start(r{c1})"), 0, 1e-6));
    // The profile at the end of the same path run the other way: the same
    // elbow, its start cap at the profile.
    const Path reversed = {{"c2", line3(gp_Pnt(40, 40, 0), gp_Pnt(40, 0, 0))},
                           {"c1", line3(gp_Pnt(40, 0, 0), gp_Pnt(0, 0, 0))}};
    SweepSpec cornered_back = circle_sweep(reversed, r0);
    cornered_back.taper = way * five;
    const ShapePtr elbow_back = sweep(cornered_back);
    CHECK(sound(elbow_back) && caps_once(elbow_back));
    CHECK_NEAR_TOL(precise_volume(*elbow_back), elbow_volume, 1e-5);
    CHECK(near(face_min_x(*elbow_back, "F5:start(r{c1})"), 0, 1e-6));
    // The profile in the middle of a path with a corner.
    const Path longer = {{"c1", line3(gp_Pnt(-20, 0, 0), gp_Pnt(40, 0, 0))},
                         {"c2", line3(gp_Pnt(40, 0, 0), gp_Pnt(40, 40, 0))}};
    SweepSpec through = circle_sweep(longer, r0);
    through.taper = way * five;
    const ShapePtr elbow_inside = sweep(through);
    CHECK(sound(elbow_inside) && caps_once(elbow_inside));
    CHECK_NEAR_TOL(precise_volume(*elbow_inside),
                   frustum(20, r0, r0 + slope * 20) + frustum(40, r0, rc) + frustum(40, rc, r2), 0.03);
    CHECK(inside(*elbow_inside, in_mitre));
  }
  // A square along the corner: its sides lean out by the angle on both
  // runs, side a = 10 + 2 s t: V about int a^2 ds.
  SweepSpec square;
  square.feature = "F5";
  square.frame = yz();
  square.regions = {rectangle(1, -5, -5, 10, 10)};
  square.path = {{"c1", line3(gp_Pnt(0, 0, 0), gp_Pnt(40, 0, 0))},
                 {"c2", line3(gp_Pnt(40, 0, 0), gp_Pnt(40, 40, 0))}};
  square.taper = five;
  const ShapePtr box_elbow = sweep(square);
  CHECK(sound(box_elbow));
  const double a1 = 10 + 2 * 80 * t;
  CHECK_NEAR_TOL(precise_volume(*box_elbow), (a1 * a1 * a1 - 1000) / (6 * t), 0.03);
  CHECK(faces_named(*box_elbow, start_cap("F5", 1)) == 1 && faces_named(*box_elbow, end_cap("F5", 1)) == 1);

  // Refused in words: with the Parallel orientation, and a narrowing taper
  // that closes the circle r / tan 5 degrees along the path, on a line and
  // past a corner.
  SweepSpec parallel = circle_sweep(line_path(0, 50), 5);
  parallel.taper = five;
  parallel.orientation = SweepOrientation::Parallel;
  CHECK(throws_with([&] { sweep(parallel); },
                    "a Taper Angle is not taken with the Parallel orientation, which keeps the profile's direction "
                    "along the path: set Orientation to Perpendicular or the Taper Angle to 0"));
  SweepSpec closing = circle_sweep(line_path(0, 100), 5);
  closing.taper = -five;
  CHECK(near(taper_closing_at(closing), 5 / t, 1e-3));
  SweepSpec closing_round = circle_sweep({{"c1", line3(gp_Pnt(0, 0, 0), gp_Pnt(40, 0, 0))},
                                          {"c2", line3(gp_Pnt(40, 0, 0), gp_Pnt(40, 40, 0))}},
                                         5);
  closing_round.taper = -five;
  CHECK(near(taper_closing_at(closing_round), 5 / t, 1e-3));
}

// (mitcad#8102) How far (radians) the walls of a sweep turn at most across the
// edges in the plane y = 0 beside x < 0, where the closed paths below have their
// profile; `count`: how many edges lie there.
double crease_at_profile(const Shape& shape, int& count) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapesAndUniqueAncestors(shape.occt(), TopAbs_EDGE, TopAbs_FACE, faces);
  count = 0;
  double most = 0.0;
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Edge edge = TopoDS::Edge(faces.FindKey(i));
    const BRepAdaptor_Curve curve(edge);
    bool there = true;
    for (int k = 0; k <= 4; ++k) {
      const gp_Pnt p =
          curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 4.0);
      there = there && std::abs(p.Y()) < 1e-4 && p.X() < 0.0;
    }
    if (!there) {
      continue;
    }
    ++count;
    // The normals of the faces on both sides, or of a face at both its ends.
    std::vector<gp_Vec> normals;
    for (const TopoDS_Shape& face : faces(i)) {
      const TopoDS_Face side = TopoDS::Face(face);
      const bool seam = BRep_Tool::IsClosed(edge, side);
      for (const bool other : {false, true}) {
        if (other && !seam) {
          continue;
        }
        double first = 0.0;
        double last = 0.0;
        const occ::handle<Geom2d_Curve> on =
            BRep_Tool::CurveOnSurface(other ? TopoDS::Edge(edge.Reversed()) : edge, side, first, last);
        const gp_Pnt2d uv = on->Value((first + last) / 2.0);
        gp_Pnt p;
        gp_Vec du;
        gp_Vec dv;
        BRepAdaptor_Surface(side).D1(uv.X(), uv.Y(), p, du, dv);
        normals.push_back(du.Crossed(dv).Normalized());
      }
    }
    CHECK(normals.size() == 2);
    if (normals.size() == 2) {
      most = std::max(most, normals[0].Crossed(normals[1]).Magnitude());
    }
  }
  return most;
}

// A Twist Angle once round a whole closed path (mitcad#8102, a report of a ring
// turned by half a turn that was refused): it closes on the profile where the
// twist turns that onto itself, and is refused with the angles that do where
// not; a taper, an end scale and a guide rail never close.
void test_twists_round_closed_paths() {
  // The report: a circle of 100 mm in XY, on the XZ plane a rectangle of
  // 5 x 30 mm about (-50, 0) with corner rounds of 2.3 mm, Distance 1 = 1.
  const double r = 2.3;
  std::vector<Segment> outline(8);
  for (std::size_t k = 0; k < 8; ++k) {
    outline[k].name = "c" + std::to_string(k + 1);
  }
  const auto line = [&outline](std::size_t k, const gp_Pnt2d& a, const gp_Pnt2d& b) {
    outline[k].kind = SegmentKind::Line;
    outline[k].start = a;
    outline[k].end = b;
  };
  const auto round = [&outline, r](std::size_t k, const gp_Pnt2d& center, double from) {
    outline[k].kind = SegmentKind::Arc;
    outline[k].center = center;
    outline[k].radius = r;
    outline[k].start_angle = from;
    outline[k].end_angle = from + kPi / 2;
  };
  line(0, gp_Pnt2d(-52.5 + r, -15), gp_Pnt2d(-47.5 - r, -15));
  round(1, gp_Pnt2d(-47.5 - r, -15 + r), -kPi / 2);
  line(2, gp_Pnt2d(-47.5, -15 + r), gp_Pnt2d(-47.5, 15 - r));
  round(3, gp_Pnt2d(-47.5 - r, 15 - r), 0);
  line(4, gp_Pnt2d(-47.5 - r, 15), gp_Pnt2d(-52.5 + r, 15));
  round(5, gp_Pnt2d(-52.5 + r, 15 - r), kPi / 2);
  line(6, gp_Pnt2d(-52.5, 15 - r), gp_Pnt2d(-52.5, -15 + r));
  round(7, gp_Pnt2d(-52.5 + r, -15 + r), kPi);
  Region rounded;
  rounded.name = "r{c1}";
  rounded.loops.push_back(Loop{outline});
  SweepSpec ring;
  ring.feature = "F5";
  ring.frame.y_axis = gp_Dir(0, 0, 1);
  ring.regions = {rounded};
  ring.path = {{"c1", arc3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), 50, 0, 2 * kPi)}};
  ring.extent2 = 0;
  ring.twist = -kPi;
  const auto sound = [](const char* what, const Shape& shape, int walls, double wanted, int runs = 1) {
    int count = 0;
    const double crease = crease_at_profile(shape, count);
    std::printf("twisted ring, %s: %d faces, volume %.9g (%.9g), %d edges at the profile, turn %.3g\n", what,
                shape.face_count(), precise_volume(shape), wanted, count, crease);
    CHECK(solids(shape).size() == 1 && BRepCheck_Analyzer(shape.occt()).IsValid());
    CHECK(shape.face_count() == walls * runs && count == walls);
    CHECK(crease < 1e-3);
    CHECK(shape.find_faces("F5:start(r{c1})").empty() && shape.find_faces("F5:end(r{c1})").empty());
    CHECK(edge_names_unique(shape));
    if (wanted > 0) {
      CHECK_NEAR_TOL(precise_volume(shape), wanted, 1e-5);
    }
  };
  const ShapePtr reported = sweep(ring);
  sound("reported", *reported, 8, (150 - (4 - kPi) * r * r) * 100 * kPi);
  for (int k = 1; k <= 8; ++k) {
    CHECK(faces_named(*reported, "F5:side(c" + std::to_string(k) + ")") == 1);
  }

  // Refused: a quarter turn, with the angles that close this profile; a taper
  // and an end scale.
  const char* turns_onto = "round a whole closed path the Twist Angle must turn the profile onto itself: for this ";
  SweepSpec refused = ring;
  refused.twist = kPi / 2;
  CHECK(throws_with([&] { sweep(refused); }, (std::string(turns_onto) + "profile a multiple of 180 deg").c_str()));
  const char* not_closing = "unsupported: tapers, end scales and guide rails round a whole closed path";
  refused = ring;
  refused.taper = 0.01;
  CHECK(throws_with([&] { sweep(refused); }, not_closing));
  refused = ring;
  refused.twist = 0;
  refused.scale = 0.5;
  CHECK(throws_with([&] { sweep(refused); }, not_closing));

  // A closed path of several curves (two lines and two arcs, the profile in the
  // middle of a line): a wall to each run between their joints, sewn into one
  // solid, one more run where the profile parts its line.
  SweepSpec several = ring;
  several.twist = kPi;
  several.path = {{"c1", line3(gp_Pnt(-50, -30, 0), gp_Pnt(-50, 30, 0))},
                  {"c2", arc3(gp_Pnt(0, 30, 0), gp_Dir(0, 0, -1), gp_Dir(-1, 0, 0), 50, 0, kPi)},
                  {"c3", line3(gp_Pnt(50, 30, 0), gp_Pnt(50, -30, 0))},
                  {"c4", arc3(gp_Pnt(0, -30, 0), gp_Dir(0, 0, -1), gp_Dir(1, 0, 0), 50, 0, kPi)}};
  const ShapePtr joined = sweep(several);
  sound("lines and arcs", *joined, 8, (150 - (4 - kPi) * r * r) * (120 + 100 * kPi), 5);
  for (int k = 0; k < 5; ++k) {
    CHECK(faces_named(*joined, "F5:side(c3)#" + std::to_string(k)) == 1);
  }

  // Refused there: a guide rail, the walls of a line that half a turn takes onto
  // itself end for end (a surface sweep: a sheet with one side), and a profile at
  // a corner of the path.
  refused = several;
  refused.twist = 0;
  refused.rail = {{"c1", arc3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), 120, 0, 2 * kPi)}};
  CHECK(throws_with([&] { sweep(refused); }, not_closing));
  refused = several;
  refused.regions.clear();
  CHECK(throws_with([&] { sweep_sheet(refused, {Path{{"c1", line3(gp_Pnt(-50, 0, -15), gp_Pnt(-50, 0, 15))}}}); },
                    (std::string(turns_onto) + "profile a multiple of 360 deg").c_str()));
  refused = several;
  refused.path = {{"c1", arc3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, -1), gp_Dir(-1, 0, 0), 50, 0, 1.5 * kPi)},
                  {"c2", line3(gp_Pnt(0, -50, 0), gp_Pnt(-50, 0, 0))}};
  CHECK(throws_with([&] { sweep(refused); }, "the path has a corner there"));

  // A triangle with a hole, off its centre: only whole turns, each wall back
  // onto itself. (Its centroid goes round the path, so that the volume is
  // the area times the path's length.)
  const std::array<gp_Pnt2d, 3> corners = {gp_Pnt2d(-53, -3), gp_Pnt2d(-45, -3), gp_Pnt2d(-53, 6)};
  std::vector<Segment> sides(3);
  for (std::size_t k = 0; k < 3; ++k) {
    sides[k].name = "c" + std::to_string(k + 1);
    sides[k].kind = SegmentKind::Line;
    sides[k].start = corners[k];
    sides[k].end = corners[(k + 1) % 3];
  }
  Region triangle;
  triangle.name = "r{c1}";
  triangle.loops.push_back(Loop{sides});
  triangle.loops.push_back(circle(4, -51, -1, 1).loops.front());
  SweepSpec whole = ring;
  whole.regions = {triangle};
  whole.twist = 2 * kPi;
  sound("whole turn", *sweep(whole), 4, (36 - kPi) * 100 * kPi);
  whole.twist = kPi;
  CHECK(throws_with([&] { sweep(whole); }, (std::string(turns_onto) + "profile a multiple of 360 deg").c_str()));

  // An ellipse closes at half a turn, which takes its one vertex to its other
  // end: two halves, each running into the other.
  Region oval = circle(1, -50, 0, 6);
  oval.name = "r{c1}";
  Segment& rim = oval.loops.front().segments.front();
  rim.kind = SegmentKind::Ellipse;
  rim.minor_radius = 3;
  SweepSpec half = ring;
  half.regions = {oval};
  half.twist = kPi;
  sound("ellipse", *sweep(half), 2, kPi * 18 * 100 * kPi);

  // Two bars that half a turn takes onto each other are one solid, whose walls
  // close after two rounds: neither bar's own walls close after one. (Without
  // the grouping of such faces each bar is closed alone, its last copy on the
  // other bar: refused, "its walls do not close round the path".)
  SweepSpec bars = ring;
  bars.regions = {rectangle(1, -56, -3, 4, 6), rectangle(5, -48, -3, 4, 6)};
  sound("two bars", *sweep(bars), 8, 2 * 24 * 100 * kPi);

  // A round hole about the path in the reported profile: its circle is not
  // turned with the outline, so that its one vertex comes back to its place and
  // its wall stays one face, with one edge at the profile. (Without the turning
  // back the vertex ends opposite its place after the half turn: the hole has
  // two edges at the profile, or its wall stays open and the sweep is refused.)
  SweepSpec bored = ring;
  bored.regions.front().loops.push_back(circle(9, -50, 0, 1).loops.front());
  sound("round hole", *sweep(bored), 9, (150 - (4 - kPi) * r * r - kPi) * 100 * kPi);

  // A circle about the path alone closes at any angle, swept as without the
  // twist: a torus, no lofted wall. (Without that way for circles alone it is
  // lofted through copies as any other profile: a closed ring too, but its wall
  // a B-spline, which nothing later makes a torus.)
  SweepSpec tube = ring;
  tube.regions = {circle(1, -50, 0, 6)};
  tube.twist = 1.0;
  const ShapePtr torus = sweep(tube);
  std::printf("twisted ring, circle: %d faces, volume %.9g\n", torus->face_count(), precise_volume(*torus));
  CHECK(solids(*torus).size() == 1 && BRepCheck_Analyzer(torus->occt()).IsValid());
  CHECK_NEAR_TOL(precise_volume(*torus), kPi * 36 * 100 * kPi, 1e-6);
  for (int f = 0; f < torus->face_count(); ++f) {
    CHECK(BRepAdaptor_Surface(torus->face(f)).GetType() == GeomAbs_Torus);
  }

  // A path that crosses itself, a figure of eight of two lines and two arcs of
  // 270 degrees, with a square of side 4 turned by a quarter: one solid from
  // pieces, which holds what the two branches share once. They cross at right
  // angles, so they share more than two round bars inside them (radius 2) and
  // less than two about them (radius 2 sqrt 2), which share 16/3 of the
  // radius cubed. (The profile lies off the figure's axes: on one the branches
  // would be mirror images, edge upon edge.) Without the pieces it is the loft
  // in one piece, which passes through itself and says nothing of it: its volume
  // counts the crossing twice, so that about 0 is shared.
  const double bend = 30;
  const double leg = bend * std::sqrt(0.5);
  const double middle = 2 * leg;
  SweepSpec eight = ring;
  eight.path = {{"c1", line3(gp_Pnt(-leg, -leg, 0), gp_Pnt(leg, leg, 0))},
                {"c2", arc3(gp_Pnt(middle, 0, 0), gp_Dir(0, 0, -1), gp_Dir(-1, 1, 0), bend, 0, 1.5 * kPi)},
                {"c3", line3(gp_Pnt(leg, -leg, 0), gp_Pnt(-leg, leg, 0))},
                {"c4", arc3(gp_Pnt(-middle, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 1, 0), bend, 0, 1.5 * kPi)}};
  const gp_Dir outwards(std::cos(2 * kPi / 3), std::sin(2 * kPi / 3), 0);
  eight.frame.origin = gp_Pnt(-middle, 0, 0).Translated(gp_Vec(outwards) * bend);
  eight.frame.x_axis = outwards;
  eight.regions = {rectangle(1, -2, -2, 4, 4)};
  eight.twist = kPi / 2;
  const ShapePtr crossed = sweep(eight);
  const double shared = 16 * (4 * bend + 3 * kPi * bend) - precise_volume(*crossed);
  std::printf("twisted figure of eight: %d faces, %.9g less than along the path\n", crossed->face_count(), shared);
  CHECK(solids(*crossed).size() == 1 && BRepCheck_Analyzer(crossed->occt()).IsValid());
  CHECK(shared > 16.0 / 3 * std::pow(2.0, 3) && shared < 16.0 / 3 * std::pow(2 * std::sqrt(2.0), 3));
  CHECK(std::any_of(crossed->infos().begin(), crossed->infos().end(),
                    [](const std::string& info) { return info.find("built in pieces") != std::string::npos; }));

  // A closed path in no plane turns the profile by itself in one round: the
  // refusal names the nearest angle that closes, and that angle does.
  const occ::handle<NCollection_HArray1<gp_Pnt>> places = new NCollection_HArray1<gp_Pnt>(1, 6);
  places->SetValue(1, gp_Pnt(-50, 0, 0));
  places->SetValue(2, gp_Pnt(-25, -45, 14));
  places->SetValue(3, gp_Pnt(28, -42, -6));
  places->SetValue(4, gp_Pnt(52, 2, 9));
  places->SetValue(5, gp_Pnt(24, 46, 17));
  places->SetValue(6, gp_Pnt(-27, 41, -8));
  GeomAPI_Interpolate through(places, true, 1.0e-7);
  through.Perform();
  CHECK(through.IsDone());
  const occ::handle<Geom_BSplineCurve> loop = through.Curve();
  loop->SetNotPeriodic();
  gp_Pnt start;
  gp_Vec along;
  loop->D1(loop->FirstParameter(), start, along);
  SweepSpec off_plane = ring;
  off_plane.path = {{"c1", bspline3(loop)}};
  off_plane.frame.origin = start;
  off_plane.frame.x_axis = gp_Dir(along.Crossed(gp_Vec(0, 0, 1)));
  off_plane.frame.y_axis = gp_Dir(along.Crossed(gp_Vec(off_plane.frame.x_axis)));
  off_plane.regions = {rectangle(1, -2, -5, 4, 10)};
  off_plane.twist = kPi / 2;
  std::string text;
  try {
    sweep(off_plane);
  } catch (const std::exception& error) {
    text = error.what();
  }
  std::printf("off the plane: %s\n", text.c_str());
  const std::string lead = std::string(turns_onto) + "profile and path ";
  const std::size_t at = text.find(lead);
  CHECK(at != std::string::npos && text.find(" deg, or a multiple of 180 deg more or less") != std::string::npos);
  if (at != std::string::npos) {
    off_plane.twist = std::stod(text.substr(at + lead.size())) * kPi / 180.0;
    const ShapePtr closed = sweep(off_plane);
    CHECK(solids(*closed).size() == 1 && BRepCheck_Analyzer(closed->occt()).IsValid());
    CHECK(closed->face_count() == 4 && edge_names_unique(*closed));
    CHECK_NEAR_TOL(precise_volume(*closed) / (40 * length_of(loop, loop->FirstParameter(), loop->LastParameter())), 1.0,
                   1e-5);
  }
}

// The poles of a body's walls that are splines.
std::vector<gp_Pnt> wall_poles(const TopoDS_Shape& body) {
  std::vector<gp_Pnt> poles;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()), false);
    if (surface.GetType() != GeomAbs_BSplineSurface) {
      continue;
    }
    const occ::handle<Geom_BSplineSurface> spline = surface.BSpline();
    for (int i = 1; i <= spline->NbUPoles(); ++i) {
      for (int j = 1; j <= spline->NbVPoles(); ++j) {
        poles.push_back(spline->Pole(i, j));
      }
    }
  }
  return poles;
}

// The largest distance from one of `from` to the nearest of `to`.
double farthest_pole(const std::vector<gp_Pnt>& from, const std::vector<gp_Pnt>& to) {
  double most = 0;
  for (const gp_Pnt& a : from) {
    double nearest = std::numeric_limits<double>::infinity();
    for (const gp_Pnt& b : to) {
      nearest = std::min(nearest, a.SquareDistance(b));
    }
    most = std::max(most, nearest);
  }
  return std::sqrt(most);
}

// (W-776) A square of 10 mm along 100 mm of the X axis. A run whose twist needs
// more than 120 copies, one per 5 degrees, has them all, and its corners follow
// the twist; one that needs 120 or fewer is the solid it was before that, the
// loft through the same copies, whatever else asked for more than 120.
void test_twists_of_many_turns() {
  constexpr double kHalf = 5;
  constexpr double kLong = 100;
  const auto square_sweep = [&](Path path, double degrees) {
    SweepSpec spec;
    spec.feature = "F5";
    spec.frame = yz();
    spec.regions = {rectangle(1, -kHalf, -kHalf, 2 * kHalf, 2 * kHalf)};
    spec.path = std::move(path);
    spec.twist = degrees * kPi / 180;
    return spec;
  };
  // The square at x, turned by `angle` about the path and sized.
  const auto square_at = [&](double x, double angle, double size) {
    std::array<gp_Pnt, 4> corners;
    for (std::size_t k = 0; k < 4; ++k) {
      const double at = angle + kPi / 4 + static_cast<double>(k) * kPi / 2;
      const double out = kHalf * std::sqrt(2.0) * size;
      corners[k] = gp_Pnt(x, out * std::cos(at), out * std::sin(at));
    }
    BRepBuilderAPI_MakeWire wire;
    for (std::size_t k = 0; k < 4; ++k) {
      wire.Add(BRepBuilderAPI_MakeEdge(corners[k], corners[(k + 1) % 4]).Edge());
    }
    return wire.Wire();
  };
  // The poles of the loft through `steps` + 1 even copies from `from` to `to`,
  // turned and sized in proportion to x.
  const auto lofted = [&](double from, double to, int steps, double degrees_per_mm, double size_per_mm) {
    BRepOffsetAPI_ThruSections loft(true, false, 1.0e-6);
    loft.CheckCompatibility(false);
    for (int k = 0; k <= steps; ++k) {
      const double x = from + (to - from) * k / steps;
      loft.AddWire(square_at(x, x * degrees_per_mm * kPi / 180, 1 + size_per_mm * std::abs(x)));
    }
    loft.Build();
    CHECK(loft.IsDone());
    return wall_poles(loft.Shape());
  };
  const auto same = [](const char* what, const Shape& solid, const std::vector<gp_Pnt>& wanted) {
    const std::vector<gp_Pnt> poles = wall_poles(solid.occt());
    CHECK(!wanted.empty() && poles.size() == wanted.size());
    const double off = std::max(farthest_pole(poles, wanted), farthest_pole(wanted, poles));
    std::printf("%s: %zu poles (%zu), at most %.3g apart\n", what, poles.size(), wanted.size(), off);
    CHECK(off <= 1e-7);
  };

  // On either side of the limit: 600 degrees need 120 steps, 605 one more.
  same("600 degrees", *sweep(square_sweep(line_path(0, kLong), 600)), lofted(0, kLong, 120, 6, 0));
  same("605 degrees", *sweep(square_sweep(line_path(0, kLong), 605)), lofted(0, kLong, 121, 6.05, 0));
  // A path of 16 lines asks for 8 copies each, 128: still 120.
  Path pieces;
  for (int k = 0; k < 16; ++k) {
    pieces.push_back({"c" + std::to_string(k + 1),
                      line3(gp_Pnt(kLong * k / 16, 0, 0), gp_Pnt(kLong * (k + 1) / 16, 0, 0))});
  }
  same("16 lines", *sweep(square_sweep(pieces, 90)), lofted(0, kLong, 120, 0.9, 0));
  // An end scale from the middle of the path: each side is a loft of its own, of
  // 120 copies, and turns by 450 of the 900 degrees, which need 90.
  SweepSpec middle = square_sweep(line_path(-kLong / 2, kLong / 2), 900);
  middle.scale = 0.5;
  std::vector<gp_Pnt> sides = lofted(-kLong / 2, 0, 120, 9, -1 / kLong);
  const std::vector<gp_Pnt> onwards = lofted(0, kLong / 2, 120, 9, -1 / kLong);
  sides.insert(sides.end(), onwards.begin(), onwards.end());
  same("900 degrees both ways", *sweep(middle), sides);

  // Seven turns, and 31, which are cut into two runs: how far the walls' edges
  // stray from the corners turned with the twist. (Seven turns through 120
  // copies stray by more than 3e-4 mm.)
  for (const auto& [turns, runs] : {std::pair{7, 1}, std::pair{31, 2}}) {
    const ShapePtr solid = sweep(square_sweep(line_path(0, kLong), 360.0 * turns));
    double most = 0;
    int along = 0;
    for (TopExp_Explorer e(solid->occt(), TopAbs_EDGE); e.More(); e.Next()) {
      const BRepAdaptor_Curve edge(TopoDS::Edge(e.Current()));
      const double first = edge.FirstParameter();
      const double last = edge.LastParameter();
      if (std::abs(edge.Value(last).X() - edge.Value(first).X()) < 1) {
        continue; // (of a cap)
      }
      ++along;
      constexpr int kLooks = 10000;
      for (int k = 0; k <= kLooks; ++k) {
        const gp_Pnt p = edge.Value(first + (last - first) * k / kLooks);
        const double back = -2 * kPi * turns * p.X() / kLong;
        const double y = p.Y() * std::cos(back) - p.Z() * std::sin(back);
        const double z = p.Y() * std::sin(back) + p.Z() * std::cos(back);
        most = std::max(most, std::hypot(std::abs(y) - kHalf, std::abs(z) - kHalf));
      }
    }
    std::printf("%d turns: %d faces, edges at most %.3g off the twist\n", turns, solid->face_count(), most);
    CHECK(along > 0 && most <= 5e-5);
    CHECK(solids(*solid).size() == 1 && valid(*solid));
    CHECK(solid->face_count() == 4 * runs + 2);
    CHECK(static_cast<int>(solid->find_faces(side("F5", 1, 0)).size()) == runs);
    CHECK_NEAR_TOL(precise_volume(*solid), 4 * kHalf * kHalf * kLong, 1e-5);
  }

  // More than 1000 turns are refused.
  CHECK(throws_with([&] { sweep(square_sweep(line_path(0, kLong), 360001)); },
                    "the Twist Angle of a sweep must lie between -360000 and 360000 deg"));
}

// The suite's parts sweeps.1-sweeps.5 (test_main.cpp), each a ctest of its
// own so that they run beside each other (mitcad#870). Every test is in
// exactly one part. The Windows round of 28.10.2026 put nearly all the time
// in the helical booleans (the helix slivers and turns, the growing helices
// and thread roots) and almost none in the plain sweeps, lofts and rails:
// sweeps.2, sweeps.3 and sweeps.5 have the slow tests and some of the quick
// ones, sweeps.1 and sweeps.4 only quick ones. guarded() prints the time of
// each test of a second or more, for moving a line when the parts drift
// apart.
void sweeps_tests_1() {
  // A parallel loft along a centre line (mitcad#547).
  guarded("parallel loft", test_parallel_loft);
  guarded("sweeps", test_sweeps);
  guarded("twists round closed paths", test_twists_round_closed_paths);
  // A body face as the profile (mitcad#543).
  guarded("face sweep", test_face_sweep);
  guarded("helices", test_helices);
  guarded("helices on cylinders", test_helices_on_cylinders);
}

void sweeps_tests_2() {
  guarded("backward sweeps", test_backward_sweeps);
  guarded("parallel turns", test_parallel_turns);
  guarded("helix slivers within the bodies' faces", test_helix_slivers_within_the_bodies_faces);
  guarded("rib outlines", test_rib_outlines);
  guarded("rib draft", test_rib_draft);
  guarded("web curves", test_web_curves);
  guarded("freecad 0.21 helices", test_freecad_0_21_helices);
}

void sweeps_tests_3() {
  mitcad_test::write_frames_at_a_crash();
  // Frenet and auxiliary frames (mitcad#539).
  guarded("sweep frames", test_sweep_frames);
  guarded("fixed binormal", test_fixed_binormal);
  guarded("rail plane", test_rail_plane);
  guarded("coils", test_coils);
  guarded("growing helices", test_growing_helices);
  guarded("lofts", test_lofts);
  guarded("thread roots rounded up to the nut's faces", test_thread_roots_rounded_up_to_the_nuts_faces);
  guarded("thread crest rounded down to a run-out", test_thread_crest_rounded_down_to_a_run_out);
  guarded("ribs", test_ribs);
}

// (mitcad#7561) A sweep or pipe whose profile stays clear of the center of
// every bend of its path cannot be turned inside out, and is not measured for
// that: the measuring took 12 of the 32 s of a long cable's solid. The shape
// keeps the measures when it was (Shape::measured). One that reaches near a
// center is measured as before; test_sweep_varied_folds.cpp has those refused.
void test_measured_only_near_a_bends_center() {
  // An S of a spline in no plane, its bends far wider than the profiles.
  const std::vector<gp_Pnt> places = {gp_Pnt(0, 0, 0),    gp_Pnt(30, 4, 0),    gp_Pnt(60, 20, 8),  gp_Pnt(90, 36, 16),
                                      gp_Pnt(120, 40, 30), gp_Pnt(150, 30, 40), gp_Pnt(180, 24, 44)};
  const occ::handle<NCollection_HArray1<gp_Pnt>> points =
      new NCollection_HArray1<gp_Pnt>(1, static_cast<int>(places.size()));
  for (std::size_t i = 0; i < places.size(); ++i) {
    points->SetValue(static_cast<int>(i) + 1, places[i]);
  }
  // (Its parameter runs with the chords' length, so unit tangents fit it as
  // they are. Scaled by OCCT, the last one is sized by the first three points:
  // 3.5 times too long, and the end turns back in a bend of radius 2.3.)
  GeomAPI_Interpolate through(points, false, 1.0e-7);
  through.Load(gp_Vec(1, 0, 0), gp_Vec(1, 0, 0), false);
  through.Perform();
  CHECK(through.IsDone());
  const Path spline = {{"c1", bspline3(through.Curve())}};
  const double length = length_of(through.Curve(), through.Curve()->FirstParameter(), through.Curve()->LastParameter());

  SweepSpec twisted = circle_sweep(bent_path(), 3);
  twisted.twist = kPi / 2;
  SweepSpec parallel = circle_sweep(spline, 3);
  parallel.orientation = SweepOrientation::Parallel;
  PipeSpec rod;
  rod.feature = "F2";
  rod.path = spline;
  rod.size = 4;
  const std::vector<std::pair<const char*, ShapePtr>> clear = {
      {"along a spline", sweep(circle_sweep(spline, 2))},
      {"along lines and an arc", sweep(circle_sweep(bent_path(), 5))},
      {"twisted", sweep(twisted)},
      {"parallel", sweep(parallel)},
      {"pipe", pipe(rod)}};
  for (const auto& [what, solid] : clear) {
    std::printf("%s: measured %d\n", what, solid->measured() ? 1 : 0);
    CHECK(!solid->measured());
  }
  CHECK_NEAR_TOL(precise_volume(*clear.front().second), kPi * 4 * length, 1e-4);

  // 15 of the arc's 20 to its center: measured, but not for a caller that
  // does it itself (a Flex item).
  SweepSpec thick = circle_sweep(bent_path(), 15);
  const ShapePtr near_center = sweep(thick);
  CHECK(near_center->measured() && (*near_center->measured())[0] > 0.0);
  thick.caller_measures = true;
  CHECK(!sweep(thick)->measured());
  rod.path = bent_path();
  rod.size = 30;
  CHECK(pipe(rod)->measured().has_value());
  rod.caller_measures = true;
  CHECK(!pipe(rod)->measured());
}

void sweeps_tests_4() {
  guarded("measured only near a bend's center", test_measured_only_near_a_bends_center);
  guarded("two rails and end scale", test_two_rails_and_end_scale);
  guarded("twists of many turns", test_twists_of_many_turns);
  guarded("pipes", test_pipes);
  guarded("helix sides on cylinders exact", test_helix_sides_on_cylinders_exact);
}

void sweeps_tests_5() {
  guarded("helices with flat ends", test_helices_with_flat_ends);
  guarded("coils with flat ends", test_coils_with_flat_ends);
  guarded("helix turns that meet in one edge", test_helix_turns_meet_in_one_edge);
  guarded("guide surfaces", test_guide_surfaces);
  guarded("guided helix over itself", test_guided_helix_over_itself);
  guarded("sweep tapers", test_sweep_tapers);
}

} // namespace test
