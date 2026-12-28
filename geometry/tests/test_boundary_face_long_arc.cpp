// SPDX-License-Identifier: MIT
// Boundary Surface networks that meet a face along an outer curve and run
// through an arc of 150 degrees or more (mitcad#7052, GitHub
// mitcad/Mitcad#1961). The kernel's spline of such an arc has a knot where
// its second derivative and its weights' first one jump; the surface through
// it was made polynomial 0.05 mm off, and a curve's continuity was blamed.
//
// Here: arcs over one chord of 60 mm, the longest of 159 degrees. It meets
// a ball's face itself; it is the far curve of a loft that meets a ball
// along a shorter arc; it meets a cylinder's face in a network with crossing
// lines. Beside a shorter arc, the far curve is a chain of tangent curves.
// Each is built with G1 and with G2, runs through its curves within the
// network's tolerance, and has the face's normal, and with G2 its curvature
// across, along the outer curve. detail::polynomial_surface refuses the
// rational surface through the long arc in words of its own, though the
// kernel's own error is within the tolerance, and makes one through shorter
// arcs polynomial within it. detail::farthest_apart tells a surface moved
// by a known way, also where only one span of it differs.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "../src/surface_polynomial.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/surface_fills.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;
constexpr double kHalfChord = 30.0;
// The network's tolerance: the surface lies on its curves within it.
constexpr double kOnCurve = 1.0e-3;
const char* const kMetFace = "F1:side(c1)";

// An arc in the plane y = `y` over the chord from x = 30 to -30 at z = 0,
// `height` high.
struct Arc {
  double y = 0.0;
  double height = 0.0;

  double radius() const { return (kHalfChord * kHalfChord + height * height) / (2.0 * height); }
  gp_Pnt centre() const { return gp_Pnt(0.0, y, height - radius()); }
  double first() const { return std::atan2(radius() - height, kHalfChord); }
  double angle(double t) const { return first() + (kPi - 2.0 * first()) * t; }
  gp_Pnt at(double t) const {
    return gp_Pnt(radius() * std::cos(angle(t)), y, centre().Z() + radius() * std::sin(angle(t)));
  }
  gp_Vec outward(double t) const { return gp_Vec(std::cos(angle(t)), 0.0, std::sin(angle(t))); }
  gp_Vec along(double t) const { return gp_Vec(-std::sin(angle(t)), 0.0, std::cos(angle(t))); }

  g::BoundaryCurve curve() const {
    g::PathCurve piece;
    piece.name = "c1";
    piece.curve.kind = g::ModelCurveKind::Conic;
    piece.curve.center = centre();
    piece.curve.normal = gp_Dir(0, -1, 0);
    piece.curve.x_axis = gp_Dir(1, 0, 0);
    piece.curve.major = radius();
    piece.curve.minor = radius();
    piece.curve.first = first();
    piece.curve.last = kPi - first();
    g::BoundaryCurve made;
    made.curves = {piece};
    made.plane = gp_Pln(gp_Pnt(0, y, 0), gp_Dir(0, 1, 0));
    return made;
  }
  // The arc's curve meeting the body's face kMetFace.
  g::BoundaryCurve meeting(const g::Shape& body, g::Continuity continuity) const {
    g::BoundaryCurve made = curve();
    made.continuity = continuity;
    made.face_body = &body;
    made.face = kMetFace;
    return made;
  }
  std::vector<gp_Pnt> points() const {
    std::vector<gp_Pnt> made;
    for (int i = 0; i <= 12; ++i) {
      made.push_back(at(i / 12.0));
    }
    return made;
  }
};

// 159 degrees; the shorter arcs turn 106 and 135.
const Arc kLong{0.0, 25.0};
const Arc kLow{0.0, 15.0};
const Arc kMiddle{10.0, 20.0};
const Arc kLongFar{60.0, 25.0};

g::PathCurve segment(gp_Pnt from, gp_Pnt to) {
  g::PathCurve piece;
  piece.name = "c2";
  piece.curve.kind = g::ModelCurveKind::Line;
  piece.curve.start = from;
  piece.curve.end = to;
  return piece;
}

g::BoundaryCurve line(gp_Pnt from, gp_Pnt to) {
  g::BoundaryCurve curve;
  curve.curves = {segment(from, to)};
  curve.plane = gp_Pln(from, gp_Dir(0, 0, 1));
  return curve;
}

// The body with its one face of the type `type` named kMetFace.
g::Shape with_met_face(const TopoDS_Shape& body, GeomAbs_SurfaceType type) {
  std::vector<g::Shape::NamedFace> named;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == type) {
      named.push_back({it.Current(), {kMetFace}});
    }
  }
  CHECK(named.size() == 1);
  return g::Shape(body, named);
}

// The ball whose equator the arc is a part of, its seam below, away from it.
g::Shape ball(const Arc& arc) {
  return with_met_face(
      BRepPrimAPI_MakeSphere(gp_Ax2(arc.centre(), gp_Dir(0, 1, 0), gp_Dir(0, 0, -1)), arc.radius()).Shape(),
      GeomAbs_Sphere);
}

// The cylinder of the arc's radius that ends at the arc's plane, 20 long.
g::Shape rod(const Arc& arc) {
  const gp_Pnt from = arc.centre().Translated(gp_Vec(0, -20, 0));
  return with_met_face(
      BRepPrimAPI_MakeCylinder(gp_Ax2(from, gp_Dir(0, 1, 0), gp_Dir(0, 0, -1)), arc.radius(), 20.0).Shape(),
      GeomAbs_Cylinder);
}

// How the sheet's face meets the ball or the rod along the arc: the most its
// normal is off the arc's radius (radians), and the most its curvature
// across the arc is off the met face's (as a share of 1 / the radius).
struct Met {
  double angle = 0.0;
  double curvature = 0.0;
};

Met met_along(const g::Shape& sheet, const Arc& arc, bool on_ball) {
  Met worst;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(sheet.face(0)));
  ShapeAnalysis_Surface projection(surface);
  constexpr int kStations = 40;
  for (int i = 0; i <= kStations; ++i) {
    const double t = static_cast<double>(i) / kStations;
    const gp_Pnt2d uv = projection.ValueOfUV(arc.at(t), 1.0e-7);
    gp_Pnt p;
    gp_Vec du, dv, duu, dvv, duv;
    surface->D2(uv.X(), uv.Y(), p, du, dv, duu, dvv, duv);
    const gp_Vec outward = arc.outward(t);
    const gp_Vec along = arc.along(t);
    const double sine = du.Crossed(dv).Normalized().Crossed(outward).Magnitude();
    worst.angle = std::max(worst.angle, std::asin(std::min(1.0, sine)));
    // Of the two derivatives, the one that does not run along the arc.
    const bool u_across = du.Normalized().Crossed(along).Magnitude() > dv.Normalized().Crossed(along).Magnitude();
    const gp_Vec slope = u_across ? du : dv;
    const gp_Vec bend = u_across ? duu : dvv;
    // A ball curves alike every way, a rod only round its axis.
    const double round = on_ball ? 1.0 : std::pow(slope.Normalized().Dot(along), 2);
    const double own = bend.Dot(outward) / slope.SquareMagnitude();
    worst.curvature = std::max(worst.curvature, std::abs(own * arc.radius() + round));
  }
  return worst;
}

// The farthest of the points from the sheet.
double off(const g::Shape& sheet, const std::vector<gp_Pnt>& points) {
  double worst = 0.0;
  for (const gp_Pnt& p : points) {
    BRepExtrema_DistShapeShape measure(BRepBuilderAPI_MakeVertex(p).Vertex(), sheet.occt());
    worst = std::max(worst, measure.IsDone() ? measure.Value() : 1.0e9);
  }
  return worst;
}

std::vector<gp_Pnt> points_of(const std::vector<Arc>& arcs) {
  std::vector<gp_Pnt> points;
  for (const Arc& arc : arcs) {
    const std::vector<gp_Pnt> own = arc.points();
    points.insert(points.end(), own.begin(), own.end());
  }
  return points;
}

// One valid face through `points` that meets the face along `arc`.
void check_sheet(const char* what, const g::Shape& sheet, const Arc& arc, bool on_ball, g::Continuity continuity,
                 const std::vector<gp_Pnt>& points) {
  CHECK(sheet.face_count() == 1);
  CHECK(BRepCheck_Analyzer(sheet.occt()).IsValid());
  const Met met = met_along(sheet, arc, on_ball);
  const double gap = off(sheet, points);
  std::printf("%s, G%d: %g mm off its curves, %g rad off the face, its curvature across %g of the face's off\n", what,
              continuity == g::Continuity::G1 ? 1 : 2, gap, met.angle, met.curvature);
  CHECK(gap <= kOnCurve);
  CHECK(met.angle <= g::kTangentTolerance);
  if (continuity == g::Continuity::G2) {
    CHECK(met.curvature <= 0.02);
  }
}

constexpr g::Continuity kBoth[] = {g::Continuity::G1, g::Continuity::G2};

void test_a_long_arc_meets_a_ball() {
  const g::Shape body = ball(kLong);
  const Arc next{25.0, 18.0};
  const Arc last{50.0, 12.0};
  const g::ShapePtr plain = g::boundary_network("F4", {kLong.curve(), next.curve(), last.curve()}, {});
  CHECK(met_along(*plain, kLong, true).angle > 0.05);
  for (const g::Continuity continuity : kBoth) {
    const g::ShapePtr sheet =
        g::boundary_network("F4", {kLong.meeting(body, continuity), next.curve(), last.curve()}, {});
    check_sheet("a long arc on a ball", *sheet, kLong, true, continuity, points_of({kLong, next, last}));
  }
}

void test_a_loft_to_a_long_arc_meets_a_ball() {
  const g::Shape body = ball(kLow);
  for (const g::Continuity continuity : kBoth) {
    const g::ShapePtr sheet =
        g::boundary_network("F4", {kLow.meeting(body, continuity), kMiddle.curve(), kLongFar.curve()}, {});
    check_sheet("a long arc across from a ball", *sheet, kLow, true, continuity,
                points_of({kLow, kMiddle, kLongFar}));
  }
}

void test_a_network_with_crossing_lines_meets_a_rod() {
  const g::Shape body = rod(kLong);
  const Arc across{60.0, 15.0};
  const std::vector<g::BoundaryCurve> crossing{line(gp_Pnt(30, 0, 0), gp_Pnt(30, 60, 0)),
                                               line(gp_Pnt(-30, 0, 0), gp_Pnt(-30, 60, 0))};
  for (const g::Continuity continuity : kBoth) {
    const g::ShapePtr sheet =
        g::boundary_network("F4", {kLong.meeting(body, continuity), across.curve()}, crossing);
    std::vector<gp_Pnt> points = points_of({kLong, across});
    points.emplace_back(30, 30, 0);
    points.emplace_back(-30, 30, 0);
    check_sheet("a long arc on a rod, with crossing lines", *sheet, kLong, false, continuity, points);
  }
}

// The far curve a line, a half circle and a line, each tangent to the next:
// one curve that is not C2 at its joins, beside an arc.
void test_a_loft_to_a_tangent_chain_meets_a_ball() {
  const g::Shape body = ball(kLow);
  const double y = 60.0;
  g::PathCurve half;
  half.name = "c3";
  half.curve.kind = g::ModelCurveKind::Conic;
  half.curve.center = gp_Pnt(0, y, 10);
  half.curve.normal = gp_Dir(0, -1, 0);
  half.curve.x_axis = gp_Dir(1, 0, 0);
  half.curve.major = kHalfChord;
  half.curve.minor = kHalfChord;
  half.curve.first = 0.0;
  half.curve.last = kPi;
  g::BoundaryCurve chain;
  chain.curves = {segment(gp_Pnt(30, y, 0), gp_Pnt(30, y, 10)), half,
                  segment(gp_Pnt(-30, y, 10), gp_Pnt(-30, y, 0))};
  chain.plane = gp_Pln(gp_Pnt(0, y, 0), gp_Dir(0, 1, 0));
  std::vector<gp_Pnt> points = kLow.points();
  points.emplace_back(30, y, 5);
  points.emplace_back(0, y, 40);
  points.emplace_back(-30, y, 5);
  for (const g::Continuity continuity : kBoth) {
    const g::ShapePtr sheet = g::boundary_network("F4", {kLow.meeting(body, continuity), chain}, {});
    check_sheet("a tangent chain across from a ball", *sheet, kLow, true, continuity, points);
  }
}

// The surface through the arcs with the weights the kernel's splines of
// them have (a network that meets nothing keeps it).
occ::handle<Geom_BSplineSurface> rational_through(const std::vector<Arc>& arcs) {
  std::vector<g::BoundaryCurve> curves;
  for (const Arc& arc : arcs) {
    curves.push_back(arc.curve());
  }
  const g::ShapePtr sheet = g::boundary_network("F4", curves, {});
  const occ::handle<Geom_BSplineSurface> surface =
      GeomConvert::SurfaceToBSplineSurface(BRep_Tool::Surface(TopoDS::Face(sheet->face(0))));
  CHECK(surface->IsURational() || surface->IsVRational());
  return surface;
}

void test_a_surface_that_is_not_made_polynomial_is_refused_in_its_own_words() {
  const std::string words = "the surface through the curves is not smooth enough";
  const occ::handle<Geom_BSplineSurface> uneven = rational_through({kLow, kLongFar});
  try {
    const occ::handle<Geom_BSplineSurface> taken = g::detail::polynomial_surface(uneven, kOnCurve);
    std::fprintf(stderr, "the surface through a long arc: no error, %g mm off, expected \"%s\"\n",
                 g::detail::farthest_apart(uneven, taken).distance, words.c_str());
    CHECK(false);
  } catch (const std::exception& error) {
    const std::string message = error.what();
    std::printf("the surface through a long arc: %s\n", message.c_str());
    CHECK(message.find(words) != std::string::npos);
  }
  // Shorter arcs, smooth throughout: polynomial within the tolerance.
  const occ::handle<Geom_BSplineSurface> given = rational_through({kLow, kMiddle});
  const occ::handle<Geom_BSplineSurface> made = g::detail::polynomial_surface(given, kOnCurve);
  CHECK(!made->IsURational() && !made->IsVRational());
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  given->Bounds(u1, u2, v1, v2);
  double worst = 0.0;
  for (int i = 0; i <= 20; ++i) {
    for (int j = 0; j <= 20; ++j) {
      const double u = u1 + (u2 - u1) * i / 20.0;
      const double v = v1 + (v2 - v1) * j / 20.0;
      worst = std::max(worst, given->Value(u, v).Distance(made->Value(u, v)));
    }
  }
  std::printf("the surface through shorter arcs: %g mm off as a polynomial\n", worst);
  CHECK(worst <= kOnCurve);
}

void test_how_far_two_surfaces_lie_apart_is_measured() {
  const occ::handle<Geom_BSplineSurface> given = rational_through({kLow, kMiddle});
  CHECK(g::detail::farthest_apart(given, given).distance == 0.0);
  const occ::handle<Geom_BSplineSurface> moved = occ::down_cast<Geom_BSplineSurface>(given->Copy());
  moved->Translate(gp_Vec(0.0, 0.0, 0.05));
  CHECK(std::abs(g::detail::farthest_apart(given, moved).distance - 0.05) < 1.0e-9);
  // One corner's pole moved: the surface leaves there by as much, and the
  // place told is that corner.
  const occ::handle<Geom_BSplineSurface> bent = occ::down_cast<Geom_BSplineSurface>(given->Copy());
  const gp_Pnt corner = given->Pole(1, 1);
  bent->SetPole(1, 1, corner.Translated(gp_Vec(0.0, 0.0, 0.05)));
  const g::detail::SurfaceMiss miss = g::detail::farthest_apart(given, bent);
  CHECK(std::abs(miss.distance - 0.05) < 1.0e-9);
  CHECK(miss.at.Distance(corner) < 1.0e-9);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(boundary_face_long_arc) {
  test::guarded("test_a_long_arc_meets_a_ball", test::test_a_long_arc_meets_a_ball);
  test::guarded("test_a_loft_to_a_long_arc_meets_a_ball", test::test_a_loft_to_a_long_arc_meets_a_ball);
  test::guarded("test_a_network_with_crossing_lines_meets_a_rod", test::test_a_network_with_crossing_lines_meets_a_rod);
  test::guarded("test_a_loft_to_a_tangent_chain_meets_a_ball", test::test_a_loft_to_a_tangent_chain_meets_a_ball);
  test::guarded("test_a_surface_that_is_not_made_polynomial_is_refused_in_its_own_words",
                test::test_a_surface_that_is_not_made_polynomial_is_refused_in_its_own_words);
  test::guarded("test_how_far_two_surfaces_lie_apart_is_measured",
                test::test_how_far_two_surfaces_lie_apart_is_measured);
  if (test::failures == 0) {
    std::puts("test_boundary_face_long_arc: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
