// SPDX-License-Identifier: MIT
// A sweep between a straight path and one guide rail that start at two
// points of the profile's outline and end together (mitcad#7388, GitHub
// #2018), reduced from a reported wing: an airfoil of two splines on the YZ
// plane from the origin to Y 100, the path from its trailing end to the tip
// at (80, 92), so that the planes square to it miss the rail's start, and
// the rail, a curve in the XY plane drawn from the tip back to the origin.
// In each plane parallel to the airfoil the section is the airfoil scaled
// to the distance between the two curves.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>
#include <string>
#include <utility>
#include <vector>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

/// How many faces have `name` (this program does not link test_main's count).
int faces_called(const Shape& shape, const std::string& name) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const auto& names = shape.face_names(i);
    count += std::find(names.begin(), names.end(), name) != names.end() ? 1 : 0;
  }
  return count;
}

constexpr double kChord = 100.0;
constexpr double kTipX = 80.0;
constexpr double kTipY = 92.0;
constexpr double kOnBody = 1.0e-5; // mm

using Bezier = std::vector<gp_Pnt2d>;

gp_Pnt2d at(const Bezier& poles, double t) {
  Bezier p = poles;
  for (std::size_t left = p.size() - 1; left > 0; --left) {
    for (std::size_t i = 0; i < left; ++i) {
      p[i] = gp_Pnt2d(p[i].X() + t * (p[i + 1].X() - p[i].X()), p[i].Y() + t * (p[i + 1].Y() - p[i].Y()));
    }
  }
  return p.front();
}

// The airfoil's upper and lower side, (Y, Z), from the origin to Y 100.
const Bezier kUpper{{0, 0}, {0, 9}, {55, 14}, {kChord, 0}};
const Bezier kLower{{0, 0}, {0, -5}, {60, -7}, {kChord, 0}};
// The rail, (X, Y), from the origin to the tip.
const Bezier kRail{{0, 0}, {25, 5}, {45, 70}, {kTipX, kTipY}};

Segment side(const char* name, const Bezier& poles) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::BSpline;
  s.degree = 3;
  s.poles = poles;
  s.knots = {0.0, 1.0};
  s.multiplicities = {4, 4};
  return s;
}

Path line(const gp_Pnt& a, const gp_Pnt& b) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Line;
  curve.start = a;
  curve.end = b;
  return {{"c3", curve}};
}

// A Bezier curve in the XY plane, drawn from its last pole back.
Path drawn_back(const Bezier& poles) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::BSpline;
  curve.degree = static_cast<int>(poles.size()) - 1;
  for (auto p = poles.rbegin(); p != poles.rend(); ++p) {
    curve.poles.emplace_back(p->X(), p->Y(), 0.0);
  }
  curve.knots.assign(poles.size(), 0.0);
  curve.knots.insert(curve.knots.end(), poles.size(), 1.0);
  curve.start = curve.poles.front();
  curve.end = curve.poles.back();
  return {{"c6", curve}};
}

SweepSpec wing() {
  SweepSpec spec;
  spec.feature = "F3";
  spec.frame.x_axis = gp_Dir(0, 1, 0);
  spec.frame.y_axis = gp_Dir(0, 0, 1);
  Region airfoil;
  airfoil.name = "r{c2,c17}";
  airfoil.loops = {Loop{{side("c2", kUpper), side("c17", kLower)}}};
  spec.regions = {airfoil};
  spec.path = line(gp_Pnt(0, kChord, 0), gp_Pnt(kTipX, kTipY, 0));
  spec.rail = drawn_back(kRail);
  spec.rail_point = RailPoint::Plane;
  spec.scaling = ProfileScaling::Scale;
  return spec;
}

// The chord of the section through the rail's point at `t`, of the root's.
double share(double t) {
  const gp_Pnt2d r = at(kRail, t);
  return (kChord + (kTipY - kChord) * r.X() / kTipX - r.Y()) / kChord;
}

double off(const Shape& body, const gp_Pnt& p) {
  double nearest = std::numeric_limits<double>::infinity();
  for (TopExp_Explorer f(body.occt(), TopAbs_FACE); f.More(); f.Next()) {
    BRepExtrema_DistShapeShape measure(BRepBuilderAPI_MakeVertex(p).Vertex(), f.Current());
    if (measure.IsDone() && measure.NbSolution() > 0) {
      nearest = std::min(nearest, measure.Value());
    }
  }
  return nearest;
}

// The area between the airfoil's sides, by its curves alone.
double airfoil_area() {
  double area = 0.0;
  constexpr int kSteps = 20000;
  for (const auto& [poles, sign] : {std::pair{&kUpper, 1.0}, std::pair{&kLower, -1.0}}) {
    gp_Pnt2d before = at(*poles, 0.0);
    for (int i = 1; i <= kSteps; ++i) {
      const gp_Pnt2d next = at(*poles, static_cast<double>(i) / kSteps);
      area += sign * (next.X() - before.X()) * (next.Y() + before.Y()) / 2.0;
      before = next;
    }
  }
  return area;
}

// The volume up to the plane X = `end`: the airfoil's area times the square
// of the sections' share, along X.
double exact_volume(double end) {
  double sum = 0.0;
  constexpr int kSteps = 20000;
  double x = 0.0;
  double before = 1.0;
  for (int i = 1; i <= kSteps && x < end; ++i) {
    const double t = static_cast<double>(i) / kSteps;
    const double next_x = std::min(end, at(kRail, t).X());
    const double next = share(t) * share(t);
    sum += (next_x - x) * (before + next) / 2.0;
    x = next_x;
    before = next;
  }
  return airfoil_area() * sum;
}

double nearest_vertex(const Shape& body, const gp_Pnt& p) {
  double nearest = std::numeric_limits<double>::infinity();
  for (TopExp_Explorer v(body.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    nearest = std::min(nearest, BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(p));
  }
  return nearest;
}

void check_wing(const Shape& body, double covered) {
  CHECK(BRepCheck_Analyzer(body.occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer s(body.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  CHECK(faces_called(body, "F3:side(c2)") == 1 && faces_called(body, "F3:side(c17)") == 1);
  CHECK(faces_called(body, "F3:start(r{c2,c17})") == 1);
  CHECK_NEAR_TOL(volume(body), exact_volume(covered * kTipX), 1e-5);
  // The root and sections on the way, off the knots and close to the tip:
  // both curves' points and points of the airfoil's two sides.
  for (const double t : {0.0, 0.07, 0.31, 0.5, 0.83, 0.99}) {
    const gp_Pnt2d rail = at(kRail, t);
    const double size = share(t);
    for (const Bezier* poles : {&kUpper, &kLower}) {
      for (const double u : {0.0, 0.2, 0.65, 1.0}) {
        const gp_Pnt2d p = at(*poles, u);
        CHECK(off(body, gp_Pnt(rail.X(), rail.Y() + size * p.X(), size * p.Y())) < kOnBody);
      }
    }
  }
}

void test_whole_path() {
  SweepSpec spec = wing();
  const ShapePtr body = sweep(spec);
  check_wing(*body, 1.0);
  CHECK(body->face_count() == 3);
  CHECK(faces_called(*body, "F3:end(r{c2,c17})") == 0);
  CHECK(nearest_vertex(*body, gp_Pnt(kTipX, kTipY, 0)) < 1e-7);
  // The path drawn from the tip to the airfoil: the same body.
  spec.path = line(gp_Pnt(kTipX, kTipY, 0), gp_Pnt(0, kChord, 0));
  check_wing(*sweep(spec), 1.0);
}

void test_part_of_the_path() {
  SweepSpec spec = wing();
  spec.extent1 = 0.9999;
  const ShapePtr body = sweep(spec);
  check_wing(*body, 0.9999);
  CHECK(body->face_count() == 4);
  const std::vector<int> ends = body->find_faces("F3:end(r{c2,c17})");
  CHECK(ends.size() == 1);
  if (ends.size() == 1) {
    // The rail's parameter in the end's plane.
    double low = 0.0;
    double high = 1.0;
    for (int i = 0; i < 100; ++i) {
      const double middle = (low + high) / 2.0;
      (at(kRail, middle).X() < 0.9999 * kTipX ? low : high) = middle;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body->face(ends.front()), props);
    const double expected = airfoil_area() * share(low) * share(low);
    CHECK(expected > 0.0 && std::abs(props.Mass() - expected) < 1e-3 * expected);
  }
}

// A rail of two lines that meet at (40, 50): a side for each, and a sweep
// that ends beside the first line has none of the second. The share of the
// chord is 0.46 at the corner and 0.73 at X 20.
void test_rail_of_two_curves() {
  SweepSpec spec = wing();
  spec.rail = line(gp_Pnt(0, 0, 0), gp_Pnt(40, 50, 0));
  spec.rail.push_back(line(gp_Pnt(40, 50, 0), gp_Pnt(kTipX, kTipY, 0)).front());
  spec.rail.back().name = "c7";
  const double area = airfoil_area();
  const ShapePtr whole = sweep(spec);
  CHECK(whole->face_count() == 5);
  CHECK_NEAR_TOL(volume(*whole), area * 40.0 / 3.0 * (1.0 + 0.46 + 2.0 * 0.46 * 0.46), 1e-5);
  spec.extent1 = 0.25;
  const ShapePtr part = sweep(spec);
  CHECK(part->face_count() == 4);
  CHECK_NEAR_TOL(volume(*part), area * 20.0 / 3.0 * (1.0 + 0.73 + 0.73 * 0.73), 1e-5);
}

void test_refused() {
  const char* const unreached = "does not reach the plane square to the path";
  // The rail ends 2 mm short of the path's end.
  SweepSpec spec = wing();
  spec.rail = drawn_back({{0, 0}, {25, 5}, {45, 70}, {kTipX - 2, kTipY - 1}});
  CHECK(throws_with([&] { sweep(spec); }, unreached));
  // It runs back on the way: planes about X 40 cross it three times.
  spec.rail = drawn_back({{0, 0}, {120, 20}, {-40, 60}, {kTipX, kTipY}});
  CHECK(throws_with([&] { sweep(spec); }, unreached));
  // It crosses the path on the way.
  spec.rail = drawn_back({{0, 0}, {20, 150}, {50, 150}, {kTipX, kTipY}});
  CHECK(throws_with([&] { sweep(spec); }, "the guide rail meets the path"));
  // Stretch keeps the planes square to the path.
  spec = wing();
  spec.scaling = ProfileScaling::Stretch;
  CHECK(throws_with([&] { sweep(spec); }, unreached));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(sweep_shared_tip) {
  test::guarded("whole path", test::test_whole_path);
  test::guarded("part of the path", test::test_part_of_the_path);
  test::guarded("rail of two curves", test::test_rail_of_two_curves);
  test::guarded("refused", test::test_refused);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("sweep shared tip: all checks passed\n");
  return 0;
}
