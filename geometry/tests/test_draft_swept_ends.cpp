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
#include <stdexcept>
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
#include "mitcad/geometry/user_error.hpp"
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
// the result. `out`: the ends lean out of the body. The volume change (0
// where the draft failed).
double drafted_ends(const char* what, const ShapePtr& shape, bool right, bool left, double degrees, bool flip,
                    bool out) {
  std::printf("  %s\n", what);
  const int right_face = end_face(*shape, 16.0);
  const int left_face = end_face(*shape, -16.0);
  CHECK(right_face >= 0 && left_face >= 0);
  if (right_face < 0 || left_face < 0) {
    return 0.0;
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
    return 0.0;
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
  return change;
}

// Each end alone and both, leaning in and out, by the angle's sign and
// (the arc's top) by Flip Pull Direction. The body is symmetric about
// x = 0: the two ends alone change its volume alike, and both by the sum of
// the two (mitcad#4642). OCCT's own integration (BRepGProp, the OCCT lab's
// vprops) put the arc top's two ends leaning out 148 mm3 apart (70 906.4
// and 70 758.2): the two results mirrored cut each other to nothing, every
// face but the drafted sphere measures the same, and that face's exact area
// (the sphere of radius 32 where y >= 0, z >= 0 and
// -16 <= x <= 16 + z tan 15) is 1814.994 mm2, as the left end's measures,
// while OCCT measured 1828.63 on the right end's; R / 3 times the 13.64
// mm2 is the 148 mm3. The drafted geometry is right (its edges' curves on
// the sphere within 3e-8 mm of the edges); the volumes here are MitCad's
// own integration (analysis/src/face_integral.cpp).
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
  const double right_in = drafted_ends("right end in", shape, true, false, 15.0, false, false);
  const double right_out = drafted_ends("right end out", shape, true, false, -15.0, false, true);
  const double left_in = drafted_ends("left end in", shape, false, true, 15.0, false, false);
  const double left_out = drafted_ends("left end out", shape, false, true, -15.0, false, true);
  const double both_in = drafted_ends("both ends in", shape, true, true, 15.0, false, false);
  const double both_out = drafted_ends("both ends out", shape, true, true, -15.0, false, true);
  // Within a millionth of the body's volume (66 242.6 mm3 with the arc).
  const double close = 1e-6 * volume_of(*shape);
  std::printf("  the ends alone apart: in %.6f, out %.6f\n", right_in - left_in, right_out - left_out);
  CHECK(std::abs(right_in - left_in) < close);
  CHECK(std::abs(right_out - left_out) < close);
  CHECK(std::abs(both_in - (right_in + left_in)) < close);
  CHECK(std::abs(both_out - (right_out + left_out)) < close);
  if (spline_top) {
    return;
  }
  // The flip turns the pull before any face is looked at: the arc's body
  // alone shows it.
  const double flipped_out = drafted_ends("both ends out by the flip", shape, true, true, 15.0, true, true);
  const double flipped_in = drafted_ends("both ends in by the flip", shape, true, true, -15.0, true, false);
  CHECK(std::abs(flipped_out - both_out) < close);
  CHECK(std::abs(flipped_in - both_in) < close);
}

void test_arc_topped_ends_drafted() { ends_drafted(false); }

void test_spline_topped_ends_drafted() { ends_drafted(true); }

// mitcad#4642: the loaf's profile with its top the arc as a rational
// quadratic B-spline (exactly the arc: the sweep turns it into a surface of
// revolution, not a sphere), swept along the path's first arc alone (radius
// 32 from (0, 32, 0) up to (0, 0, 32)) and joined to the slab. Where the
// sweep ends, its end face in the plane y = 0 stands 4 high at x = +-16,
// between the slab's top (z = 23.71) and the top (z = 27.71), which runs on
// past x = 16 falling at 30 degrees. Split at z = 10, the end x = 16 of the
// upper half leaning out by 30 degrees or more about z = 10 would have to
// make that face vanish (at the slab's top it leans out 13.71 tan a, the top
// continued meets the slab's top 6.93 out): the kernel cannot recompute the
// edge there, in the OCCT lab from 30 to 45 degrees; the lower half drafts
// at 40 degrees out and 15 in.
ShapePtr first_arc_body() {
  const gp_Pnt2d right(16.0, kHigh);
  const gp_Pnt2d left(-16.0, kHigh);
  Segment top;
  top.name = "c1";
  top.kind = SegmentKind::BSpline;
  top.degree = 2;
  // The tangents at the arc's ends (60 and 120 degrees) meet on the Y axis
  // at 32 / cos 30; the middle weight is cos 30.
  top.poles = {right, gp_Pnt2d(0.0, kRadius / std::cos(kPi / 6.0)), left};
  top.weights = {1.0, std::cos(kPi / 6.0), 1.0};
  top.knots = {0.0, 1.0};
  top.multiplicities = {3, 3};
  top.start = right;
  top.end = left;
  Region region;
  region.name = "r1";
  region.loops.push_back(Loop{{top, line("c2", left, gp_Pnt2d(-16.0, kLow)),
                               line("c3", gp_Pnt2d(-16.0, kLow), gp_Pnt2d(16.0, kLow)),
                               line("c4", gp_Pnt2d(16.0, kLow), right)}});
  SweepSpec sweep_spec;
  sweep_spec.feature = "F3";
  sweep_spec.regions = {region};
  sweep_spec.path = {{"c5", path_arc(0.0, 0.0, kRadius, 0.0, kPi / 2.0)}};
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

// The name of the face an error's places mark, or empty.
std::string placed_face(const std::string& error) {
  const std::string mark = "{\"kind\":\"face\",\"name\":\"";
  const std::size_t at = error.find(mark);
  if (at == std::string::npos) {
    return std::string();
  }
  const std::size_t from = at + mark.size();
  const std::size_t to = error.find('"', from);
  return to == std::string::npos ? std::string() : error.substr(from, to - from);
}

// Two Sides and Symmetric about z = 10 where the upper half's end cannot be
// drafted: refused in words, as One Side refuses it, the swept top marked
// (a face of the body drafted, by its own name, not a piece's); and where
// both halves can be drafted, the draft is made.
void test_two_sided_refused_beside_swept_top() {
  const ShapePtr shape = first_arc_body();
  CHECK(valid(*shape));
  CHECK(solid_count(*shape) == 1);
  const int right_face = end_face(*shape, 16.0);
  CHECK(right_face >= 0);
  if (right_face < 0) {
    return;
  }
  // The swept top is a surface of revolution: a free-form face for the
  // refusal (faceops.cpp, past_free_form_end).
  int revolved = 0;
  for (int i = 0; i < shape->face_count(); ++i) {
    revolved += BRepAdaptor_Surface(shape->face(i)).GetType() == GeomAbs_SurfaceOfRevolution ? 1 : 0;
  }
  CHECK(revolved >= 1);
  DraftSpec spec;
  spec.faces = {shape->face_names(right_face).front()};
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, 0.0, 10.0), gp_Dir(0.0, 0.0, 1.0)));
  spec.tangent_chain = true;
  const double degree = kPi / 180.0;
  struct Case {
    const char* name;
    double angle;
    double angle2;
  };
  // A negative angle leans the end out (wider away from the plane).
  const Case refused[] = {{"two sides, 40 degrees out above and 15 in below", -40.0, 15.0},
                          {"symmetric, 40 degrees out", -40.0, -40.0}};
  for (const Case& c : refused) {
    std::printf("  %s\n", c.name);
    spec.angle = c.angle * degree;
    spec.angle2 = c.angle2 * degree;
    bool said = false;
    try {
      draft("F9", *shape, spec);
      std::printf("    built, not refused\n");
    } catch (const std::runtime_error& error) {
      const std::string message = error_message(error.what());
      std::printf("    refused: %s\n", message.c_str());
      said = message.find("leans out past the end of this curved face") != std::string::npos;
      CHECK(message.find("F3") == std::string::npos && message.find("F5") == std::string::npos &&
            message.find("F9") == std::string::npos);
      // The swept top, by a name the body drafted has.
      const std::string marked = placed_face(error.what());
      const std::vector<int> found = marked.empty() ? std::vector<int>() : shape->find_faces(marked);
      CHECK(found.size() == 1);
      if (found.size() == 1) {
        CHECK(BRepAdaptor_Surface(shape->face(found.front())).GetType() == GeomAbs_SurfaceOfRevolution);
      }
    } catch (const std::exception& error) {
      std::printf("    failed otherwise: %s\n", error.what());
    }
    CHECK(said);
  }
  // 15 degrees out above and in below, and symmetric 15 out: both halves
  // drafted, one valid solid of the same faces' names.
  const Case made[] = {{"two sides, 15 degrees out above and in below", -15.0, 15.0},
                       {"symmetric, 15 degrees out", -15.0, -15.0}};
  for (const Case& c : made) {
    std::printf("  %s\n", c.name);
    spec.angle = c.angle * degree;
    spec.angle2 = c.angle2 * degree;
    try {
      const ShapePtr drafted = draft("F9", *shape, spec);
      CHECK(valid(*drafted));
      CHECK(solid_count(*drafted) == 1);
      CHECK(!drafted->find_faces(spec.faces.front()).empty());
    } catch (const std::exception& error) {
      std::printf("    the draft failed: %s\n", error.what());
      CHECK(false);
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_swept_ends) {
  test::guarded("ends of the arc-topped sweep drafted", test::test_arc_topped_ends_drafted);
  test::guarded("ends of the spline-topped sweep drafted", test::test_spline_topped_ends_drafted);
  test::guarded("two-sided drafts refused beside a swept top", test::test_two_sided_refused_beside_swept_top);
  if (test::failures == 0) {
    std::puts("test_draft_swept_ends: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
