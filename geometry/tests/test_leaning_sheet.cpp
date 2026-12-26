// SPDX-License-Identifier: MIT
// Tapered surface extrusions of curves (extrude_leaning_sheet, mitcad#6980).
// - A spline like the reported one, 20 mm up at 3 degrees: one face whose far
//   edge lies 20 tan(3 deg) = 1.0482 mm to the curve's left (to its right for
//   -3 degrees), its near edge the curve; the face looks the way the untapered
//   extrusion's does.
// - A line gives a plane and an arc a cone, their areas worked out by hand;
//   two sides of different tapers two faces, opposite tapers one plane.
// - Corners: two lines, a line and an arc at an angle (the edge between them
//   on both surfaces), a line and a spline either way, a tangent joint.
// - A circle's wall is the solid Extrude's without its caps.
// - A direction off the plane's normal, a helix along its axis.
// - Folded and crossing walls, and a curve along the direction, in words.
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

const gp_Dir kUp(0, 0, 1);

// The shape's faces of that name.
int walls_named(const g::Shape& shape, const std::string& name) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const auto names = shape.face_names(i);
    count += std::find(names.begin(), names.end(), name) != names.end() ? 1 : 0;
  }
  return count;
}

double rad(double degrees) { return degrees * kPi / 180.0; }

g::PathCurve line(const std::string& name, const gp_Pnt& a, const gp_Pnt& b) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

// An arc about (x, y) counter-clockwise from one angle (degrees) to another.
g::PathCurve arc(const std::string& name, double x, double y, double radius, double from, double to) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Conic;
  piece.curve.center = gp_Pnt(x, y, 0);
  piece.curve.normal = kUp;
  piece.curve.x_axis = gp_Dir(1, 0, 0);
  piece.curve.major = radius;
  piece.curve.minor = radius;
  piece.curve.first = rad(from);
  piece.curve.last = rad(to);
  piece.curve.closed = to - from >= 360.0;
  return piece;
}

// The parabola arch from `a` through the middle of `top` and the chord to `b`.
g::PathCurve arch(const std::string& name, const gp_Pnt& a, const gp_Pnt& top, const gp_Pnt& b) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::BSpline;
  piece.curve.degree = 2;
  piece.curve.poles = {a, top, b};
  piece.curve.knots = {0, 0, 0, 1, 1, 1};
  return piece;
}

// From (0, 0) over (30, 12) to (60, 0), as the reported spline.
g::PathCurve reported() { return arch("c1", gp_Pnt(0, 0, 0), gp_Pnt(30, 24, 0), gp_Pnt(60, 0, 0)); }

ShapePtr leaning(const g::Path& chain, double one, double taper_one, double two = 0.0, double taper_two = 0.0,
                 const gp_Dir& direction = kUp, const gp_Dir& view = kUp, bool left = true) {
  g::SheetTaper taper;
  taper.one = rad(taper_one);
  taper.two = rad(taper_two);
  taper.view = view;
  taper.left = {left};
  return g::extrude_leaning_sheet("F2", {chain}, gp_Vec(), direction, one, two, taper);
}

double area(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

GeomAbs_SurfaceType type_of(const g::Shape& shape, const std::string& name) {
  const std::vector<int> found = shape.find_faces(name);
  if (found.size() != 1) {
    std::fprintf(stderr, "%d faces named %s\n", static_cast<int>(found.size()), name.c_str());
    return GeomAbs_OtherSurface;
  }
  return BRepAdaptor_Surface(shape.face(found.front())).GetType();
}

double off(const TopoDS_Shape& shape, const gp_Pnt& point) {
  const BRepExtrema_DistShapeShape nearest(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  return nearest.IsDone() ? nearest.Value() : 1.0e9;
}

bool valid_sheet(const g::Shape& shape, int faces) {
  if (shape.face_count() != faces) {
    std::fprintf(stderr, "%d faces, expected %d\n", shape.face_count(), faces);
    return false;
  }
  return BRepCheck_Analyzer(shape.occt()).IsValid() && !TopExp_Explorer(shape.occt(), TopAbs_SOLID).More();
}

// The edges that lie at the height `z`.
std::vector<TopoDS_Edge> edges_at(const g::Shape& shape, double z) {
  std::vector<TopoDS_Edge> result;
  for (int i = 0; i < shape.edge_count(); ++i) {
    const TopoDS_Edge edge = TopoDS::Edge(shape.edge(i));
    const BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    if (std::abs(curve.Value(first).Z() - z) < 1e-6 && std::abs(curve.Value((first + last) / 2).Z() - z) < 1e-6 &&
        std::abs(curve.Value(last).Z() - z) < 1e-6) {
      result.push_back(edge);
    }
  }
  return result;
}

// Whether the faces of two sheets of one curve look the same way there.
bool looks_alike(const g::Shape& one, const g::Shape& two) {
  const auto normal = [](const g::Shape& shape) {
    const TopoDS_Face face = shape.face(0);
    const BRepAdaptor_Surface surface(face);
    gp_Pnt at;
    gp_Vec du;
    gp_Vec dv;
    surface.D1((surface.FirstUParameter() + surface.LastUParameter()) / 2,
               (surface.FirstVParameter() + surface.LastVParameter()) / 2, at, du, dv);
    gp_Vec n = du.Crossed(dv);
    return face.Orientation() == TopAbs_REVERSED ? n.Reversed() : n;
  };
  return normal(one).Dot(normal(two)) > 0.0;
}

void test_a_spline_leans_to_its_offset() {
  const double moved = 20.0 * std::tan(rad(3.0));
  CHECK_NEAR(moved, 1.0481555856608242);
  for (const double sign : {1.0, -1.0}) {
    const ShapePtr sheet = leaning({reported()}, 20.0, sign * 3.0);
    CHECK(valid_sheet(*sheet, 1));
    CHECK(walls_named(*sheet, "F2:side(c1)") == 1);
    const std::vector<TopoDS_Edge> low = edges_at(*sheet, 0.0);
    const std::vector<TopoDS_Edge> far = edges_at(*sheet, 20.0);
    CHECK(low.size() == 1 && far.size() == 1);
    if (low.size() != 1 || far.size() != 1) {
      return;
    }
    // The curve and its offset at every parameter: the parabola's point and
    // the unit vector to its left there.
    double worst = 0.0;
    for (int i = 0; i <= 20; ++i) {
      const double t = i / 20.0;
      const gp_Pnt on(60.0 * t, 48.0 * t * (1.0 - t), 0.0);
      const gp_Vec along(60.0, 48.0 * (1.0 - 2.0 * t), 0.0);
      const gp_Vec to_left = gp_Vec(-along.Y(), along.X(), 0.0).Normalized();
      worst = std::max(worst, off(low.front(), on));
      worst = std::max(worst, off(far.front(), on.Translated(to_left * (sign * moved) + gp_Vec(0, 0, 20))));
      // Halfway up, half as far: straight in between.
      worst = std::max(worst, off(sheet->occt(), on.Translated(to_left * (sign * moved / 2) + gp_Vec(0, 0, 10))));
    }
    if (!(worst < 1e-5)) {
      std::fprintf(stderr, "the spline's wall lies %.3g mm off\n", worst);
    }
    CHECK(worst < 1e-5);
    const ShapePtr straight = g::extrude_sheet("F2", {{reported()}}, gp_Vec(), kUp, 20.0, 0.0);
    CHECK(looks_alike(*sheet, *straight));
  }
  // To the chain's right where the taper is told so (a chain that runs
  // against its curve's drawing).
  const ShapePtr right = leaning({reported()}, 20.0, 3.0, 0.0, 0.0, kUp, kUp, false);
  CHECK(off(right->occt(), gp_Pnt(30, 12.0 - moved, 20)) < 1e-5);
}

void test_a_line_is_a_plane_and_an_arc_a_cone() {
  const double c = std::cos(rad(3.0));
  const double moved = 20.0 * std::tan(rad(3.0));
  const g::PathCurve straight = line("c1", gp_Pnt(0, 0, 0), gp_Pnt(30, 0, 0));
  const ShapePtr plane = leaning({straight}, 20.0, 3.0);
  CHECK(valid_sheet(*plane, 1));
  CHECK(type_of(*plane, "F2:side(c1)") == GeomAbs_Plane);
  CHECK_NEAR(area(plane->occt()), 600.0 / c);
  CHECK(off(plane->occt(), gp_Pnt(30, moved, 20)) < 1e-7);
  CHECK(looks_alike(*plane, *g::extrude_sheet("F2", {{straight}}, gp_Vec(), kUp, 20.0, 0.0)));
  // A quarter of radius 10 counter-clockwise: its left lies inwards.
  const g::PathCurve quarter = arc("c2", 0, 0, 10, 0, 90);
  for (const double sign : {1.0, -1.0}) {
    const ShapePtr cone = leaning({quarter}, 20.0, sign * 3.0);
    CHECK(valid_sheet(*cone, 1));
    CHECK(type_of(*cone, "F2:side(c2)") == GeomAbs_Cone);
    CHECK_NEAR(area(cone->occt()), kPi / 2 * (20.0 - sign * moved) / 2 * 20.0 / c);
    CHECK(off(cone->occt(), gp_Pnt(0, 10 - sign * moved, 20)) < 1e-7);
    CHECK(looks_alike(*cone, *g::extrude_sheet("F2", {{quarter}}, gp_Vec(), kUp, 20.0, 0.0)));
    // Down from the plane too, to the same side of the curve.
    const ShapePtr down = leaning({quarter}, 20.0, sign * 3.0, 0.0, 0.0, kUp.Reversed());
    CHECK(valid_sheet(*down, 1));
    CHECK(type_of(*down, "F2:side(c2)") == GeomAbs_Cone);
    CHECK(off(down->occt(), gp_Pnt(0, 10 - sign * moved, -20)) < 1e-7);
    CHECK(looks_alike(*down, *g::extrude_sheet("F2", {{quarter}}, gp_Vec(), kUp.Reversed(), 20.0, 0.0)));
  }
}

void test_two_sides_lean_by_their_own_tapers() {
  const g::Path straight = {line("c1", gp_Pnt(0, 0, 0), gp_Pnt(30, 0, 0))};
  const ShapePtr both = leaning(straight, 10.0, 3.0, 6.0, -5.0);
  CHECK(valid_sheet(*both, 2));
  CHECK(walls_named(*both, "F2:side(c1)#0") == 1);
  CHECK(walls_named(*both, "F2:side(c1)#1") == 1);
  CHECK_NEAR(area(both->occt()), 300.0 / std::cos(rad(3.0)) + 180.0 / std::cos(rad(5.0)));
  CHECK(off(both->occt(), gp_Pnt(15, 10.0 * std::tan(rad(3.0)), 10)) < 1e-7);
  CHECK(off(both->occt(), gp_Pnt(15, -6.0 * std::tan(rad(5.0)), -6)) < 1e-7);
  // Straight through the curve's plane: one plane.
  const ShapePtr one = leaning(straight, 10.0, 3.0, 6.0, -3.0);
  CHECK(valid_sheet(*one, 1));
  CHECK_NEAR(area(one->occt()), 480.0 / std::cos(rad(3.0)));
  // One side tapered, the other straight; a spline's two walls share its edge.
  CHECK(valid_sheet(*leaning({reported()}, 20.0, 3.0, 5.0, 0.0), 2));
  CHECK(valid_sheet(*leaning({arc("c2", 0, 0, 10, 0, 90)}, 20.0, 3.0, 5.0, 0.0), 2));
  // A side that ends on the other's (signed distances): from 4 to 10 up.
  const ShapePtr part = leaning(straight, 10.0, 3.0, -4.0, 0.0);
  CHECK(valid_sheet(*part, 1));
  CHECK_NEAR(area(part->occt()), 180.0 / std::cos(rad(3.0)));
  CHECK(off(part->occt(), gp_Pnt(0, 4.0 * std::tan(rad(3.0)), 4)) < 1e-7);
}

void test_walls_meet_at_corners() {
  const double t = std::tan(rad(10.0));
  // An L that turns left: 10 degrees over 8 mm take 1.41 off both lines on
  // its left and add it on its right.
  const g::Path ell = {line("c1", gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0)), line("c2", gp_Pnt(10, 0, 0), gp_Pnt(10, 5, 0))};
  for (const double sign : {1.0, -1.0}) {
    const double moved = sign * 8.0 * t;
    const ShapePtr sheet = leaning(ell, 8.0, sign * 10.0);
    CHECK(valid_sheet(*sheet, 2));
    CHECK_NEAR(area(sheet->occt()), 8.0 / std::cos(rad(10.0)) * ((20.0 - moved) / 2 + (10.0 - moved) / 2));
    CHECK(off(sheet->occt(), gp_Pnt(10 - moved, moved, 8)) < 1e-7);
  }
  // A line into an arc at a right angle: the arc of radius 10 about (0, 0)
  // from (10, 0), reached along the x axis. The moved line and circle meet
  // at the height h at x = sqrt((10 - m)^2 - m^2), y = m, a conic.
  const g::Path mixed = {line("c1", gp_Pnt(2, 0, 0), gp_Pnt(10, 0, 0)), arc("c2", 0, 0, 10, 0, 90)};
  for (const double sign : {1.0, -1.0}) {
    const ShapePtr sheet = leaning(mixed, 8.0, sign * 10.0);
    CHECK(valid_sheet(*sheet, 2));
    CHECK(type_of(*sheet, "F2:side(c1)") == GeomAbs_Plane);
    CHECK(type_of(*sheet, "F2:side(c2)") == GeomAbs_Cone);
    double worst = 0.0;
    for (const double h : {2.0, 4.0, 6.0, 8.0}) {
      const double m = sign * h * t;
      const gp_Pnt at(std::sqrt((10 - m) * (10 - m) - m * m), m, h);
      worst = std::max(worst, off(sheet->face(sheet->find_faces("F2:side(c1)").front()), at));
      worst = std::max(worst, off(sheet->face(sheet->find_faces("F2:side(c2)").front()), at));
    }
    if (!(worst < 1e-6)) {
      std::fprintf(stderr, "the corner's edge lies %.3g mm off\n", worst);
    }
    CHECK(worst < 1e-6);
  }
  // Two arcs at an angle, and a line running tangentially into an arc.
  CHECK(valid_sheet(*leaning({arc("c1", 0, 0, 10, 0, 90), arc("c2", -10, 10, 10, 0, 90)}, 8.0, 5.0), 2));
  CHECK(valid_sheet(*leaning({arc("c1", 0, 0, 10, 0, 90), arc("c2", -10, 10, 10, 0, 90)}, 8.0, -5.0), 2));
  const ShapePtr smooth =
      leaning({line("c1", gp_Pnt(10, -20, 0), gp_Pnt(10, 0, 0)), arc("c2", 0, 0, 10, 0, 90)}, 8.0, 5.0);
  CHECK(valid_sheet(*smooth, 2));
  CHECK(type_of(*smooth, "F2:side(c2)") == GeomAbs_Cone);
  // A line and a spline at an angle, parting and crossing.
  for (const double sign : {1.0, -1.0}) {
    const ShapePtr sheet = leaning({reported(), line("c2", gp_Pnt(60, 0, 0), gp_Pnt(90, 0, 0))}, 20.0, sign * 3.0);
    CHECK(valid_sheet(*sheet, 2));
    CHECK(walls_named(*sheet, "F2:side(c1)") == 1);
    CHECK(type_of(*sheet, "F2:side(c2)") == GeomAbs_Plane);
    CHECK(off(sheet->occt(), gp_Pnt(30, 12 + sign * 20.0 * std::tan(rad(3.0)), 20)) < 1e-5);
  }
}

void test_closed_curves_lean_as_a_profile() {
  // A circle run counter-clockwise leans outwards to its right.
  const ShapePtr sheet = leaning({arc("c1", 5, 5, 10, 0, 360)}, 20.0, 3.0, 0.0, 0.0, kUp, kUp, false);
  CHECK(valid_sheet(*sheet, 1));
  CHECK(type_of(*sheet, "F2:side(c1)") == GeomAbs_Cone);
  g::Region disc = g::circle_region(5, 5, 10);
  disc.loops[0].segments[0].name = "c1";
  disc.name = "r{c1}";
  g::ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions = {disc};
  spec.side1.distance = 20.0;
  spec.side1.taper = rad(3.0);
  const ShapePtr walls = g::open_faces(*g::extrude_feature(spec), "F2", {"start", "end", "mid"});
  CHECK_NEAR(area(sheet->occt()), area(walls->occt()));
  CHECK(off(sheet->occt(), gp_Pnt(15.0 + 20.0 * std::tan(rad(3.0)), 5, 20)) < 1e-7);
  // A triangle of lines, its corners parted and closed.
  const g::Path triangle = {line("c1", gp_Pnt(0, 0, 0), gp_Pnt(30, 0, 0)), line("c2", gp_Pnt(30, 0, 0), gp_Pnt(0, 30, 0)),
                            line("c3", gp_Pnt(0, 30, 0), gp_Pnt(0, 0, 0))};
  CHECK(valid_sheet(*leaning(triangle, 10.0, 5.0), 3));
  CHECK(valid_sheet(*leaning(triangle, 10.0, -5.0), 3));
  // An arch closed by its chord: its walls part at both corners.
  CHECK(valid_sheet(*leaning({reported(), line("c2", gp_Pnt(60, 0, 0), gp_Pnt(0, 0, 0))}, 20.0, 3.0), 2));
}

void test_a_direction_off_the_normal() {
  // Along (1, 0, 2): at the distance 20 the curves lie 20 / sqrt(5) along x,
  // 40 / sqrt(5) up, and moved by 20 tan(3 deg) in their plane.
  const gp_Dir slanted(1, 0, 2);
  const gp_Vec end = gp_Vec(slanted) * 20.0;
  const double moved = 20.0 * std::tan(rad(3.0));
  const ShapePtr plane = leaning({line("c1", gp_Pnt(0, 0, 0), gp_Pnt(0, 30, 0))}, 20.0, 3.0, 0.0, 0.0, slanted);
  CHECK(valid_sheet(*plane, 1));
  CHECK(type_of(*plane, "F2:side(c1)") == GeomAbs_Plane);
  CHECK(off(plane->occt(), gp_Pnt(-moved, 30, 0).Translated(end)) < 1e-6);
  const ShapePtr sheet = leaning({reported()}, 20.0, 3.0, 0.0, 0.0, slanted);
  CHECK(valid_sheet(*sheet, 1));
  CHECK(off(sheet->occt(), gp_Pnt(30, 12 + moved, 0).Translated(end)) < 1e-5);
}

void test_a_helix_leans_along_its_axis() {
  g::PathCurve helix;
  helix.name = "c1";
  helix.curve.kind = g::ModelCurveKind::Helix;
  helix.curve.center = gp_Pnt(0, 0, 0);
  helix.curve.normal = kUp;
  helix.curve.x_axis = gp_Dir(1, 0, 0);
  helix.curve.major = 10.0;
  helix.curve.minor = 30.0;
  helix.curve.first = 0.0;
  helix.curve.last = kPi;
  const ShapePtr sheet = leaning({helix}, 5.0, 10.0);
  CHECK(valid_sheet(*sheet, 1));
  // Halfway round, at (0, 10, 7.5), its left lies towards the axis.
  CHECK(off(sheet->occt(), gp_Pnt(0, 10.0 - 5.0 * std::tan(rad(10.0)), 12.5)) < 1e-5);
}

void test_what_does_not_lean_is_refused_in_words() {
  // The arch's smallest radius, at its top, is 60^2 / 96 = 37.5: moved 40 to
  // its right (inwards) it folds, to its left it does not.
  const double steep = std::atan(2.0) * 180.0 / kPi;
  CHECK(throws_with([&] { leaning({reported()}, 20.0, -steep); }, "a leaning wall folds"));
  CHECK(throws_with([&] { leaning({reported()}, 20.0, -steep); }, "the curve c1 bends with a radius of 37.5"));
  CHECK(valid_sheet(*leaning({reported()}, 20.0, steep), 1));
  // An arc that closes up, and a line that two corners eat away.
  CHECK(throws_with([] { leaning({arc("c2", 0, 0, 5, 0, 90)}, 20.0, 20.0); }, "a leaning wall folds"));
  const g::Path channel = {line("c1", gp_Pnt(0, 20, 0), gp_Pnt(0, 0, 0)), line("c2", gp_Pnt(0, 0, 0), gp_Pnt(4, 0, 0)),
                           line("c3", gp_Pnt(4, 0, 0), gp_Pnt(4, 20, 0))};
  CHECK(throws_with([&] { leaning(channel, 20.0, 10.0); }, "the line c2 shrinks to nothing"));
  // Legs that close on each other above a wider foot.
  const g::Path vase = {line("c1", gp_Pnt(8, 20, 0), gp_Pnt(0, 0, 0)), line("c2", gp_Pnt(0, 0, 0), gp_Pnt(20, 0, 0)),
                        line("c3", gp_Pnt(20, 0, 0), gp_Pnt(12, 20, 0))};
  CHECK(throws_with([&] { leaning(vase, 20.0, 10.0); }, "the leaning walls cross each other"));
  // A line along the direction, and an angle of a quarter turn.
  CHECK(throws_with([] { leaning({line("c1", gp_Pnt(0, 0, 0), gp_Pnt(0, 0, 9))}, 5.0, 3.0); },
                    "has no side to lean its wall to"));
  CHECK(throws_with([] { leaning({reported()}, 5.0, 90.0); }, "between -90 and 90 degrees"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(leaning_sheet) {
  test::guarded("test_a_spline_leans_to_its_offset", test::test_a_spline_leans_to_its_offset);
  test::guarded("test_a_line_is_a_plane_and_an_arc_a_cone", test::test_a_line_is_a_plane_and_an_arc_a_cone);
  test::guarded("test_two_sides_lean_by_their_own_tapers", test::test_two_sides_lean_by_their_own_tapers);
  test::guarded("test_walls_meet_at_corners", test::test_walls_meet_at_corners);
  test::guarded("test_closed_curves_lean_as_a_profile", test::test_closed_curves_lean_as_a_profile);
  test::guarded("test_a_direction_off_the_normal", test::test_a_direction_off_the_normal);
  test::guarded("test_a_helix_leans_along_its_axis", test::test_a_helix_leans_along_its_axis);
  test::guarded("test_what_does_not_lean_is_refused_in_words", test::test_what_does_not_lean_is_refused_in_words);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
