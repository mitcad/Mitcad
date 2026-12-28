// SPDX-License-Identifier: MIT
// Lofts along one rail between sections turned about an edge or a point
// they share (mitcad#7061, MitCad Cloud report #2553: a model airplane's
// wingtip, a figure of its own here). The airfoil lies in the plane z = 0,
// its nose at the origin and its blunt trailing edge at y = 100; the tip
// profile stands at right angles on that trailing edge in the plane y = 100,
// pointed at (0, 100, 60); one rail bows from the nose to the tip.
//
// A single rail moved the whole section with it, the shared trailing edge
// too: it swung out into the body and back, a slit with the sides folded
// over beside it. Now the loft stays at the shared edge: a valid solid,
// nothing found by Check Geometry, no side face along the shared edge, the
// rail on it, solid next to the shared edge, and a closed mesh as the view
// draws it. The same for
// - rectangles of one width, free and with a Perpendicular start: every
//   point runs along the rail's curve scaled from the shared edge, so the
//   volume is the width times the area the rail sweeps about that edge;
// - circles that touch at one point between their corners, the rail a
//   quarter circle about it: a quarter of a horn torus;
// - a surface loft of two lines from one point.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/geometry_check.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kOnRail = 1.0e-4; // mm
constexpr double kChord = 100.0;
constexpr double kTip = 60.0;

using Poles = std::array<gp_Pnt, 4>;

// The rail from the nose to the tip, bowed out, seen from the shared edge.
const Poles kRail{gp_Pnt(0, 0, 0), gp_Pnt(0, 20, 32), gp_Pnt(0, 60, 56), gp_Pnt(0, kChord, kTip)};

gp_Pnt bezier_point(const Poles& p, double t) {
  const double s = 1.0 - t;
  return gp_Pnt(p[0].XYZ() * (s * s * s) + p[1].XYZ() * (3 * s * s * t) + p[2].XYZ() * (3 * s * t * t) +
                p[3].XYZ() * (t * t * t));
}

gp_Vec bezier_velocity(const Poles& p, double t) {
  const double s = 1.0 - t;
  return gp_Vec(p[0], p[1]) * (3 * s * s) + gp_Vec(p[1], p[2]) * (6 * s * t) + gp_Vec(p[2], p[3]) * (3 * t * t);
}

g::Path rail_of(const Poles& poles) {
  g::PathCurve piece;
  piece.name = "c90";
  piece.curve.kind = g::ModelCurveKind::BSpline;
  piece.curve.degree = 3;
  piece.curve.poles.assign(poles.begin(), poles.end());
  piece.curve.knots = {0, 0, 0, 0, 1, 1, 1, 1};
  return {piece};
}

g::Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

g::Segment cubic(const std::string& name, const std::vector<gp_Pnt2d>& poles) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::BSpline;
  s.degree = 3;
  s.poles = poles;
  s.knots = {0, 1};
  s.multiplicities = {4, 4};
  return s;
}

g::LoftSection region_of(const std::string& name, const std::vector<g::Segment>& segments) {
  g::LoftSection section;
  section.region.name = name;
  section.region.loops.push_back(g::Loop{segments});
  return section;
}

// A section in the plane y = kChord, x along X, y up along Z.
g::LoftSection upright(g::LoftSection section) {
  section.frame.origin = gp_Pnt(0, kChord, 0);
  section.frame.x_axis = gp_Dir(1, 0, 0);
  section.frame.y_axis = gp_Dir(0, 0, 1);
  return section;
}

// The airfoil: rounded at the nose, 3 mm thick at the trailing edge c2.
g::LoftSection airfoil() {
  return region_of("r{base}", {cubic("c1", {gp_Pnt2d(0, 0), gp_Pnt2d(9, 0), gp_Pnt2d(7, 60), gp_Pnt2d(1.5, kChord)}),
                               line("c2", 1.5, kChord, -1.5, kChord),
                               cubic("c3", {gp_Pnt2d(-1.5, kChord), gp_Pnt2d(-7, 60), gp_Pnt2d(-9, 0),
                                            gp_Pnt2d(0, 0)})});
}

// The pointed tip profile on the trailing edge.
g::LoftSection pointed_tip() {
  return upright(region_of("r{tip}", {line("c1", -1.5, 0, 1.5, 0),
                                      cubic("c2", {gp_Pnt2d(1.5, 0), gp_Pnt2d(1.8, 20), gp_Pnt2d(1.2, 45),
                                                   gp_Pnt2d(0, kTip)}),
                                      cubic("c3", {gp_Pnt2d(0, kTip), gp_Pnt2d(-1.2, 45), gp_Pnt2d(-1.8, 20),
                                                   gp_Pnt2d(-1.5, 0)})}));
}

g::LoftSection rectangle_of(const std::string& name, double height) {
  return region_of(name, {line("c1", -2, 0, 2, 0), line("c2", 2, 0, 2, height), line("c3", 2, height, -2, height),
                          line("c4", -2, height, -2, 0)});
}

g::LoftSpec spec_of(const g::LoftSection& base, const g::LoftSection& tip, const Poles& rail) {
  g::LoftSpec spec;
  spec.feature = "F5";
  spec.sections = {base, tip};
  spec.rails = {rail_of(rail)};
  return spec;
}

// How far the rail's points lie off the shape at most.
double off_rail(const g::Shape& body, const Poles& rail) {
  double worst = 0.0;
  for (int k = 0; k <= 16; ++k) {
    const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(bezier_point(rail, k / 16.0)).Vertex();
    // The nearest face, not the solid: a point inside is not on it.
    double nearest = 1.0e9;
    for (int f = 0; f < body.face_count(); ++f) {
      BRepExtrema_DistShapeShape distance(vertex, body.face(f));
      if (distance.IsDone() && distance.NbSolution() > 0) {
        nearest = std::min(nearest, distance.Value());
      }
    }
    worst = std::max(worst, nearest);
  }
  return worst;
}

int sides_of(const g::Shape& body) {
  int sides = 0;
  for (int f = 0; f < body.face_count(); ++f) {
    for (const std::string& name : body.face_names(f)) {
      if (name.rfind("F5:side(", 0) == 0) {
        ++sides;
        break;
      }
    }
  }
  return sides;
}

// The body meshed as the view meshes it: its triangles close up (their
// areas' vectors sum to nothing) round the body's volume.
void check_mesh(const g::Shape& body) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(body.occt()).Shape();
  const BRepMesh_IncrementalMesh mesher(copy, 0.05, false, 0.2, false);
  CHECK(mesher.IsDone());
  gp_XYZ area(0, 0, 0);
  double total = 0.0;
  double volume = 0.0;
  for (TopExp_Explorer it(copy, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(face, location);
    CHECK(!mesh.IsNull());
    if (mesh.IsNull()) {
      continue;
    }
    for (int t = 1; t <= mesh->NbTriangles(); ++t) {
      int a = 0;
      int b = 0;
      int c = 0;
      mesh->Triangle(t).Get(a, b, c);
      if (face.Orientation() == TopAbs_REVERSED) {
        std::swap(b, c);
      }
      const gp_XYZ p = mesh->Node(a).Transformed(location.Transformation()).XYZ();
      const gp_XYZ q = mesh->Node(b).Transformed(location.Transformation()).XYZ();
      const gp_XYZ r = mesh->Node(c).Transformed(location.Transformation()).XYZ();
      const gp_XYZ cross = (q - p).Crossed(r - p);
      area += cross * 0.5;
      total += cross.Modulus() * 0.5;
      volume += p.Dot(cross) / 6.0;
    }
  }
  std::printf("  mesh: area %.6g, its vectors' sum %.3g, volume %.6g\n", total, area.Modulus(), volume);
  CHECK(area.Modulus() <= 1.0e-6 * total);
  CHECK_NEAR_TOL(volume, g::volume(body), 0.01);
}

// Nothing found by Check Geometry, faces crossing each other looked for.
void check_clean(const g::Shape& body) {
  const g::GeometryCheck found = g::check_geometry(body);
  CHECK(found.valid);
  CHECK(!found.intersections_failed);
  for (const g::CheckFinding& finding : found.findings) {
    std::printf("  found: %s %s at (%.4f, %.4f, %.4f)\n", g::check_kind_word(finding.kind), finding.detail.c_str(),
                finding.at.X(), finding.at.Y(), finding.at.Z());
  }
  CHECK(found.findings.empty());
}

void check_solid(const char* what, const g::LoftSpec& spec, const g::Shape& body, const Poles& rail, int sides) {
  const double off = off_rail(body, rail);
  std::printf("%s: %d faces, %d sides, volume %.9g, the rail %.3g mm off\n", what, body.face_count(), sides_of(body),
              g::volume(body), off);
  CHECK(BRepCheck_Analyzer(body.occt()).IsValid());
  check_clean(body);
  CHECK(sides_of(body) == sides);
  CHECK(body.face_count() == sides + 2);
  for (const auto& [role, section] : {std::pair<const char*, std::size_t>{"start", 0}, {"end", 1}}) {
    CHECK(body.find_faces(g::face_name(spec.feature, role, spec.sections[section].region.name)).size() == 1);
  }
  CHECK(off <= kOnRail);
  check_mesh(body);
}

// Solid all round the shared edge's middle, close to it, where the slit was.
void check_solid_at_edge(const g::Shape& body) {
  for (const double reach : {1.0, 5.0, 15.0}) {
    for (const double degrees : {10.0, 45.0, 80.0}) {
      const double angle = degrees * kPi / 180.0;
      const gp_Pnt p(0, kChord - reach * std::cos(angle), reach * std::sin(angle));
      BRepClass3d_SolidClassifier classifier(body.occt(), p, 1.0e-7);
      CHECK(classifier.State() == TopAbs_IN);
    }
  }
}

// The area the rail sweeps about the shared edge (y = kChord, z = 0), by
// Simpson's rule (exact for the quintic within 1e-9).
double swept_area(const Poles& rail) {
  constexpr int kSteps = 200;
  double sum = 0.0;
  for (int k = 0; k <= kSteps; ++k) {
    const double t = static_cast<double>(k) / kSteps;
    const gp_Pnt p = bezier_point(rail, t);
    const gp_Vec d = bezier_velocity(rail, t);
    const double f = (p.Y() - kChord) * d.Z() - p.Z() * d.Y();
    sum += (k == 0 || k == kSteps ? 1.0 : (k % 2 == 1 ? 4.0 : 2.0)) * f;
  }
  return std::abs(sum / (3.0 * kSteps)) / 2.0;
}

void test_wingtip() {
  const g::LoftSpec spec = spec_of(airfoil(), pointed_tip(), kRail);
  const ShapePtr body = g::loft(spec);
  // The upper and the lower side; none along the trailing edge.
  check_solid("wingtip", spec, *body, kRail, 2);
  check_solid_at_edge(*body);
  // The tip profile first: the same solid.
  g::LoftSpec turned = spec;
  std::reverse(turned.sections.begin(), turned.sections.end());
  const ShapePtr back = g::loft(turned);
  CHECK(BRepCheck_Analyzer(back->occt()).IsValid());
  CHECK_NEAR_TOL(g::volume(*back), g::volume(*body), 1.0e-5);
}

void test_rectangles() {
  // The rail leaves the first rectangle straight up, as Perpendicular asks.
  const Poles rail{gp_Pnt(0, 0, 0), gp_Pnt(0, 0, 30), gp_Pnt(0, 50, 60), gp_Pnt(0, kChord, kTip)};
  const double expected = 4.0 * swept_area(rail);
  for (const bool perpendicular : {false, true}) {
    g::LoftSpec spec = spec_of(rectangle_of("r{base}", kChord), upright(rectangle_of("r{tip}", kTip)), rail);
    if (perpendicular) {
      spec.start.kind = g::LoftEnd::Kind::Perpendicular;
    }
    const ShapePtr body = g::loft(spec);
    // Two halves of the outer edge's side and the two flat sides.
    check_solid(perpendicular ? "rectangles, perpendicular" : "rectangles", spec, *body, rail, 4);
    check_solid_at_edge(*body);
    std::printf("  volume expected %.9g\n", expected);
    CHECK_NEAR_TOL(g::volume(*body), expected, 1.0e-5);
  }
}

g::LoftSection circle_section(const std::string& name, double y) {
  g::Segment s;
  s.name = "c1";
  s.kind = g::SegmentKind::Circle;
  s.center = gp_Pnt2d(0, y);
  s.radius = 10;
  return region_of(name, {s});
}

void test_touching_circles() {
  // Circles of radius 10 that touch the X axis at (0, 100, 0), away from
  // where their curves start, and a quarter circle of radius 20 about it
  // (a Bezier within 0.03 %).
  const double k = 20.0 * 0.5522847498;
  const Poles rail{gp_Pnt(0, kChord - 20, 0), gp_Pnt(0, kChord - 20, k), gp_Pnt(0, kChord - k, 20),
                   gp_Pnt(0, kChord, 20)};
  const g::LoftSpec spec = spec_of(circle_section("r{base}", kChord - 10), upright(circle_section("r{tip}", 10)), rail);
  const ShapePtr body = g::loft(spec);
  std::printf("touching circles: %d faces, volume %.9g\n", body->face_count(), g::volume(*body));
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(sides_of(*body) == 2);
  CHECK(off_rail(*body, rail) <= kOnRail);
  // The disc's area times the way of its centre.
  CHECK_NEAR_TOL(g::volume(*body), kPi * 100.0 * (10.0 * kPi / 2.0), 2.0e-3);
}

void test_surface_of_lines() {
  // Two lines from one point, the rail from the one's far end to the
  // other's: one face, whole and not folded.
  const gp_Pnt corner(0, kChord, 0);
  const Poles rail{gp_Pnt(0, 0, 0), gp_Pnt(6, 20, 32), gp_Pnt(12, 60, 56), gp_Pnt(12, kChord, kTip)};
  const auto chain = [&corner](const std::string& name, const gp_Pnt& far_end) {
    g::PathCurve piece;
    piece.name = name;
    piece.curve.kind = g::ModelCurveKind::Line;
    piece.curve.start = corner;
    piece.curve.end = far_end;
    g::LoftSection section;
    section.kind = g::LoftSection::Kind::Chain;
    section.chain = {piece};
    return section;
  };
  g::LoftSpec spec = spec_of(chain("c1", rail.front()), chain("c1", rail.back()), rail);
  spec.solid = false;
  const ShapePtr sheet = g::loft(spec);
  std::printf("surface of lines: %d faces, the rail %.3g mm off\n", sheet->face_count(), off_rail(*sheet, rail));
  CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
  CHECK(sheet->face_count() == 1);
  CHECK(off_rail(*sheet, rail) <= kOnRail);
  const g::GeometryCheck found = g::check_geometry(*sheet);
  CHECK(found.counts[static_cast<std::size_t>(g::CheckKind::SelfIntersectingFace)] == 0);
  CHECK(found.counts[static_cast<std::size_t>(g::CheckKind::InvalidGeometry)] == 0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(loft_rail_shared_edge) {
  test::guarded("wingtip", test::test_wingtip);
  test::guarded("rectangles", test::test_rectangles);
  test::guarded("touching circles", test::test_touching_circles);
  test::guarded("surface of lines", test::test_surface_of_lines);
  if (test::failures == 0) {
    std::puts("test_loft_rail_shared_edge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
