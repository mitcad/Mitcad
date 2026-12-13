// SPDX-License-Identifier: MIT
// Drafts of the flat ends of a swept body whose top is the sweep's curved
// face (mitcad#4499), on a reported design rebuilt here from its dimensions.
//
// The loaf: a profile in the XY plane (an arc of radius 32 about the origin
// from x = 16 round to x = -16, two lines 4 down and the line across at
// y = 23.71) swept along a tangent chain of three arcs in the plane x = 0
// (radius 32 about the origin from (0, 32, 0) up to (0, 0, 32), radius 85.69
// down to (0, -49.37, 16.35), radius 20 down to (0, -57.85, 0)); joined to the
// slab that fills it, extruded across x = -16..16 from an outline in the
// plane x = 0 (the line z = 0 from y = -49.56 to y = 23.71, the sweep's inner
// arcs of radius 23.71, 77.41 and 11.71). Its top is a sphere, a torus and a
// nose turned from the profile's arc; its two flat ends, x = 16 and x = -16,
// are each one planar face under them. They are drafted 15 degrees about the
// XY plane, each alone and both, leaning in and out (the angle's sign and
// Flip Pull Direction). Leaning in, the end at x = 16 meets the torus across
// the torus's seam; leaning out, the ends cut the torus in two loops and
// meet the nose only past the profile's arc, which the draft continues
// (port patch 4499).
//
// The same body with the profile's top a spline (a quadratic through the
// arc's ends and its middle) instead of the arc: the swept faces turn the
// spline, and leaning out the draft continues it straight on.
//
// Expected: a valid body of one solid; the drafted end leans by 15 degrees,
// its foot stays on the XY plane; the volume changes by the wedge between
// the end and its drafted plane: tan 15 times the end's first moment about
// the XY plane (its area times its centroid's height), more where the end
// leans in under the top (the top rises inward), less where it leans out
// (the top continues past its edge falling away).

#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 32.0;
const double kHigh = std::sqrt(kRadius * kRadius - 16.0 * 16.0); // 27.71, the arc's ends
const double kLow = kHigh - 4.0;                                  // 23.71, the line across
constexpr double kSlabEnd = -49.56283480269598;
constexpr double kBigCentre = -53.69267318488112;
const gp_Pnt2d kKnee(-44.59857090335544, 9.573247757455032);
constexpr double kNoseCentre = -37.850021881593904;
// Where the path's middle arc meets its last (y, z).
const gp_Pnt2d kNoseJoin(-49.373383634607485, 16.34662454175742);
const double kTan = std::tan(15.0 * kPi / 180.0);

Segment line(const std::string& name, const gp_Pnt2d& from, const gp_Pnt2d& to) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = from;
  s.end = to;
  return s;
}

double angle_of(const gp_Pnt2d& centre, const gp_Pnt2d& p) { return std::atan2(p.Y() - centre.Y(), p.X() - centre.X()); }

// The arc counter-clockwise about `centre` from `from` to `to`.
Segment arc(const std::string& name, const gp_Pnt2d& centre, const gp_Pnt2d& from, const gp_Pnt2d& to) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Arc;
  s.center = centre;
  s.radius = centre.Distance(from);
  s.start_angle = angle_of(centre, from);
  s.end_angle = angle_of(centre, to);
  if (s.end_angle < s.start_angle) {
    s.end_angle += 2.0 * kPi;
  }
  s.start = from;
  s.end = to;
  return s;
}

// The quadratic spline from `from` to `to` pulled towards `pull`.
Segment spline(const std::string& name, const gp_Pnt2d& from, const gp_Pnt2d& pull, const gp_Pnt2d& to) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::BSpline;
  s.degree = 2;
  s.poles = {from, pull, to};
  s.knots = {0.0, 1.0};
  s.multiplicities = {3, 3};
  s.start = from;
  s.end = to;
  return s;
}

// The profile in the XY plane: the top (the arc, or the spline through the
// arc's ends and its middle), down 4 at x = -16, across, up 4 at x = 16.
Region profile(bool spline_top) {
  const gp_Pnt2d right(16.0, kHigh);
  const gp_Pnt2d left(-16.0, kHigh);
  Region region;
  region.name = "r1";
  // A quadratic's middle lies halfway between its middle pole and its ends'
  // midpoint: through (0, 32) for a pole at 2 * 32 - 27.71.
  Segment top = spline_top ? spline("c1", right, gp_Pnt2d(0.0, 2.0 * kRadius - kHigh), left)
                           : arc("c1", gp_Pnt2d(0.0, 0.0), right, left);
  region.loops.push_back(Loop{{top, line("c2", left, gp_Pnt2d(-16.0, kLow)),
                               line("c3", gp_Pnt2d(-16.0, kLow), gp_Pnt2d(16.0, kLow)),
                               line("c4", gp_Pnt2d(16.0, kLow), right)}});
  return region;
}

// The arc in the plane x = 0 about (0, y, z) of `radius` from `first` to
// `last` (counter-clockwise about +X from +Y).
ModelCurve path_arc(double y, double z, double radius, double first, double last) {
  ModelCurve arc;
  arc.kind = ModelCurveKind::Conic;
  arc.center = gp_Pnt(0.0, y, z);
  arc.normal = gp_Dir(1.0, 0.0, 0.0);
  arc.x_axis = gp_Dir(0.0, 1.0, 0.0);
  arc.major = radius;
  arc.minor = radius;
  arc.first = first;
  arc.last = last;
  return arc;
}

// The tangent chain of three arcs in the plane x = 0: radius 32 about the
// origin from (0, 32, 0) up to (0, 0, 32), radius 85.69 about
// (0, 0, -53.69) down to (0, -49.37, 16.35), radius 20 about (0, -37.85, 0)
// down to (0, -57.85, 0).
Path path() {
  const double knee = std::atan2(kNoseJoin.Y() - kBigCentre, kNoseJoin.X());
  return {{"c5", path_arc(0.0, 0.0, kRadius, 0.0, kPi / 2.0)},
          {"c6", path_arc(0.0, kBigCentre, kRadius - kBigCentre, kPi / 2.0, knee)},
          {"c7", path_arc(kNoseCentre, 0.0, 20.0, knee, kPi)}};
}

// The slab's outline in the plane x = 0 (u along y, v along z).
Region slab_outline() {
  const gp_Pnt2d origin(0.0, 0.0);
  const gp_Pnt2d foot(kSlabEnd, 0.0);
  const gp_Pnt2d inner(kLow, 0.0);
  const gp_Pnt2d top(0.0, kLow);
  Region region;
  region.name = "r2";
  // Clockwise and counter-clockwise arcs alike run counter-clockwise from
  // their start: the outline is walked foot, inner, top, knee, foot.
  region.loops.push_back(Loop{{line("c11", foot, inner), arc("c12", origin, inner, top),
                               arc("c13", gp_Pnt2d(0.0, kBigCentre), top, kKnee),
                               arc("c14", gp_Pnt2d(kNoseCentre, 0.0), kKnee, foot)}});
  return region;
}

ShapePtr body(bool spline_top) {
  SweepSpec sweep_spec;
  sweep_spec.feature = "F3";
  sweep_spec.regions = {profile(spline_top)};
  sweep_spec.path = path();
  const ShapePtr swept = sweep(sweep_spec);
  ExtrudeSpec extrude_spec;
  extrude_spec.feature = "F5";
  extrude_spec.frame.origin = gp_Pnt(0.0, 0.0, 0.0);
  extrude_spec.frame.x_axis = gp_Dir(0.0, 1.0, 0.0);
  extrude_spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  extrude_spec.direction = gp_Dir(1.0, 0.0, 0.0);
  extrude_spec.regions = {slab_outline()};
  extrude_spec.start = -16.0;
  extrude_spec.end = 16.0;
  const ShapePtr slab = extrude(extrude_spec);
  const BooleanResult joined = boolean(BooleanOp::Join, {swept.get()}, *slab);
  CHECK(joined.pieces.size() == 1);
  return joined.pieces.front().shape;
}

bool valid(const Shape& shape) { return BRepCheck_Analyzer(shape.occt()).IsValid(); }

int solid_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

double volume_of(const Shape& shape) { return mass_properties(shape).volume; }

// The planar face lying in the plane x = `x`: its index, or -1.
int end_face(const Shape& shape, double x) {
  for (int i = 0; i < shape.face_count(); ++i) {
    if (BRepAdaptor_Surface(shape.face(i)).GetType() != GeomAbs_Plane) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::AddOptimal(shape.face(i), box, false, false);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(x0 - x) < 1e-6 && std::abs(x1 - x) < 1e-6) {
      return i;
    }
  }
  return -1;
}

// The face's first moment about the XY plane: its area times its
// centroid's height.
double moment(const Shape& shape, int face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape.face(face), props);
  return props.Mass() * props.CentreOfMass().Z();
}

// Drafts the ends at x = 16 (`right`) and x = -16 (`left`) of `shape` by
// `degrees` about the XY plane, with `flip` reversing the pull, and checks
// the result. `out`: the ends lean out of the body.
void drafted_ends(const char* what, const ShapePtr& shape, bool right, bool left, double degrees, bool flip,
                  bool out) {
  std::printf("  %s\n", what);
  const int right_face = end_face(*shape, 16.0);
  const int left_face = end_face(*shape, -16.0);
  CHECK(right_face >= 0 && left_face >= 0);
  if (right_face < 0 || left_face < 0) {
    return;
  }
  DraftSpec spec;
  double wedges = 0.0;
  if (right) {
    spec.faces.push_back(shape->face_names(right_face).front());
    wedges += kTan * moment(*shape, right_face);
  }
  if (left) {
    spec.faces.push_back(shape->face_names(left_face).front());
    wedges += kTan * moment(*shape, left_face);
  }
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)));
  spec.angle = degrees * kPi / 180.0;
  spec.flip = flip;
  spec.tangent_chain = true;
  ShapePtr drafted;
  try {
    drafted = draft("F9", *shape, spec);
  } catch (const std::exception& error) {
    std::printf("    the draft failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(valid(*drafted));
  CHECK(solid_count(*drafted) == 1);
  for (const std::string& name : spec.faces) {
    CHECK(!drafted->find_faces(name).empty());
  }
  // At y = -20 the slab stands 21.09 high; at z = 20 the drafted end stands
  // 20 tan 15 = 5.36 out of or into the body, at its foot where it was.
  const double lean = out ? 1.0 : -1.0;
  const std::pair<bool, double> ends[] = {{right, 16.0}, {left, -16.0}};
  for (const auto& [drafted_side, x] : ends) {
    const double outward = x > 0 ? 1.0 : -1.0;
    const double at = drafted_side ? x + outward * lean * 20.0 * kTan : x;
    CHECK(inside(*drafted, gp_Pnt(at - outward * 0.5, -20.0, 20.0)));
    CHECK(!inside(*drafted, gp_Pnt(at + outward * 0.5, -20.0, 20.0)));
    CHECK(inside(*drafted, gp_Pnt(x - outward * 0.05, -20.0, 0.05)));
    CHECK(!inside(*drafted, gp_Pnt(x + outward * 0.05, -20.0, 0.05)));
  }
  const double change = volume_of(*drafted) - volume_of(*shape);
  std::printf("    volume change %.3f, wedges %.3f\n", change, wedges);
  if (out) {
    CHECK(change > 0.7 * wedges && change < 1.001 * wedges);
  } else {
    CHECK(-change > 0.999 * wedges && -change < 1.3 * wedges);
  }
}

// Each end alone and both, leaning in and out, by the angle's sign and by
// Flip Pull Direction.
void ends_drafted(bool spline_top) {
  const ShapePtr shape = body(spline_top);
  CHECK(valid(*shape));
  CHECK(solid_count(*shape) == 1);
  CHECK(end_face(*shape, 16.0) >= 0);
  CHECK(end_face(*shape, -16.0) >= 0);
  // The swept faces turn the profile's top: with the spline, none of them
  // is a sphere or a torus.
  int round = 0;
  for (int i = 0; i < shape->face_count(); ++i) {
    const GeomAbs_SurfaceType type = BRepAdaptor_Surface(shape->face(i)).GetType();
    round += type == GeomAbs_Sphere || type == GeomAbs_Torus ? 1 : 0;
  }
  CHECK(spline_top ? round == 0 : round >= 1);
  // A positive angle about the plane's normal leans the end in towards the
  // pull (narrower higher up); the flip or a negative angle leans it out.
  drafted_ends("right end in", shape, true, false, 15.0, false, false);
  drafted_ends("right end out", shape, true, false, -15.0, false, true);
  drafted_ends("left end in", shape, false, true, 15.0, false, false);
  drafted_ends("left end out", shape, false, true, -15.0, false, true);
  drafted_ends("both ends in", shape, true, true, 15.0, false, false);
  drafted_ends("both ends out", shape, true, true, -15.0, false, true);
  drafted_ends("both ends out by the flip", shape, true, true, 15.0, true, true);
  drafted_ends("both ends in by the flip", shape, true, true, -15.0, true, false);
}

void test_arc_topped_ends_drafted() { ends_drafted(false); }

void test_spline_topped_ends_drafted() { ends_drafted(true); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_swept_ends) {
  test::guarded("ends of the arc-topped sweep drafted", test::test_arc_topped_ends_drafted);
  test::guarded("ends of the spline-topped sweep drafted", test::test_spline_topped_ends_drafted);
  if (test::failures == 0) {
    std::puts("test_draft_swept_ends: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
