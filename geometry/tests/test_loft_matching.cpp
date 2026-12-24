// SPDX-License-Identifier: MIT
// A loft's matching points, inner sections crossed at right angles and
// connection lines (mitcad#4669). Two 40 mm squares 30 mm apart lofted as
// they are have four connection lines, each straight up from a corner;
// matched corner to the next corner round (a quarter turn) the loft is one
// valid solid whose connection lines run from each corner of the first
// square to the matched corner of the second. A circle matched at a point
// of a square's side meets that point. Three circles whose centres step
// sideways are crossed at right angles at the middle one: the side's
// normal there is square to the circles' normal (within 1e-6) all round,
// where the loft without it leans by more than a degree; with end
// conditions too. Matching points with rails, off their section or in
// another order round a section, and a crossed first section, a ruled
// crossing loft and a crossed section out of any plane are refused in
// words.
//
// mitcad#6198: open chains, two lines a quarter turn apart: two matches at
// their ends, or one, join the ends picked, either way round; one match
// between the ends keeps the automatic pairing of the ends, Reverse Edge
// Pairing the other; two matches inside chains given in opposite
// directions; three sections, the line through the points of a match
// running through the middle one's. A ruled loft through three squares
// turned a quarter between the first two, and a closed one round an axis. A
// hollow loft and Keep Opening with the outside turned a quarter and the
// opening straight, and both turned. Three circles along two rails that
// cross the middle one at right angles are crossed so all round it; rails
// that lean there are refused. Refused in words: an end matched with a
// point between the ends (the sections named by their places beside a
// point section), another order along an open section, an outline matched
// with an opening.
//
// mitcad#6357: smooth lofts whose sections go round a ring, closed through
// three squares and open through four a quarter turn apart, matched at one,
// two and three points: the volume of the untwisted loft and every corner's
// line. A loft along three rails two thirds of the way round. Two squares in
// one plane beside each other's centers, drawn opposite ways round.

#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_Surface.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/sketch_ref.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;

g::Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

Region round(int curve, double cx, double cy, double radius) {
  g::Segment s;
  s.name = "c" + std::to_string(curve);
  s.kind = g::SegmentKind::Circle;
  s.center = gp_Pnt2d(cx, cy);
  s.radius = radius;
  Region region;
  region.loops.push_back(g::Loop{{s}});
  region.name = "r{" + s.name + "}";
  return region;
}

// A square of side `side` round the origin, lines c<first>..c<first + 3>
// counter-clockwise from its bottom side.
Region square(int first, double side) {
  const double h = side / 2;
  Region region;
  region.loops.emplace_back();
  auto& segments = region.loops.front().segments;
  segments.push_back(line("c" + std::to_string(first), -h, -h, h, -h));
  segments.push_back(line("c" + std::to_string(first + 1), h, -h, h, h));
  segments.push_back(line("c" + std::to_string(first + 2), h, h, -h, h));
  segments.push_back(line("c" + std::to_string(first + 3), -h, h, -h, -h));
  region.name = "r{c" + std::to_string(first) + "}";
  return region;
}

g::LoftSection region_at(double z, const Region& region) {
  g::LoftSection section;
  section.frame.origin = gp_Pnt(0, 0, z);
  section.region = region;
  return section;
}

g::LoftSpec loft_of(std::vector<g::LoftSection> sections) {
  g::LoftSpec spec;
  spec.feature = "F9";
  spec.sections = std::move(sections);
  return spec;
}

bool valid(const g::Shape& shape) { return BRepCheck_Analyzer(shape.occt()).IsValid(); }

// Whether some line runs from `a` to `b` (either way), its ends within
// 1e-6 mm of them.
bool has_line(const std::vector<std::vector<gp_Pnt>>& lines, const gp_Pnt& a, const gp_Pnt& b) {
  for (const std::vector<gp_Pnt>& points : lines) {
    if (points.size() < 2) {
      continue;
    }
    const gp_Pnt& p = points.front();
    const gp_Pnt& q = points.back();
    if ((p.Distance(a) < 1e-6 && q.Distance(b) < 1e-6) || (p.Distance(b) < 1e-6 && q.Distance(a) < 1e-6)) {
      return true;
    }
  }
  return false;
}

void test_squares_as_they_are() {
  const g::LoftSpec spec = loft_of({region_at(0, square(1, 40)), region_at(30, square(5, 40))});
  const ShapePtr loft = g::loft(spec);
  CHECK(valid(*loft));
  const std::vector<std::vector<gp_Pnt>> lines = g::loft_connections(spec, *loft);
  CHECK(lines.size() == 4);
  for (const auto& [x, y] : std::vector<std::pair<double, double>>{{20, 20}, {-20, 20}, {-20, -20}, {20, -20}}) {
    CHECK(has_line(lines, gp_Pnt(x, y, 0), gp_Pnt(x, y, 30)));
  }
  for (const std::vector<gp_Pnt>& points : lines) {
    CHECK(points.size() == 17);
  }
}

void test_squares_a_quarter_turn() {
  g::LoftSpec spec = loft_of({region_at(0, square(1, 40)), region_at(30, square(5, 40))});
  // Each corner of the first square meets the next corner round of the
  // second: two matches make the turn.
  spec.matches = {{gp_Pnt(20, 20, 0), gp_Pnt(-20, 20, 30)}, {gp_Pnt(-20, 20, 0), gp_Pnt(-20, -20, 30)}};
  const ShapePtr loft = g::loft(spec);
  CHECK(valid(*loft));
  const std::vector<std::vector<gp_Pnt>> lines = g::loft_connections(spec, *loft);
  CHECK(lines.size() == 4);
  CHECK(has_line(lines, gp_Pnt(20, 20, 0), gp_Pnt(-20, 20, 30)));
  CHECK(has_line(lines, gp_Pnt(-20, 20, 0), gp_Pnt(-20, -20, 30)));
  CHECK(has_line(lines, gp_Pnt(-20, -20, 0), gp_Pnt(20, -20, 30)));
  CHECK(has_line(lines, gp_Pnt(20, -20, 0), gp_Pnt(20, 20, 30)));
  // No line runs straight up any more.
  CHECK(!has_line(lines, gp_Pnt(20, 20, 0), gp_Pnt(20, 20, 30)));
}

void test_circle_to_a_side_of_a_square() {
  g::LoftSpec spec = loft_of({region_at(0, round(1, 0, 0, 20)), region_at(30, square(5, 40))});
  // The circle's point on the X axis meets the middle of the square's
  // bottom side.
  spec.matches = {{gp_Pnt(20, 0, 0), gp_Pnt(0, -20, 30)}};
  const ShapePtr loft = g::loft(spec);
  CHECK(valid(*loft));
  const std::vector<std::vector<gp_Pnt>> lines = g::loft_connections(spec, *loft);
  CHECK(has_line(lines, gp_Pnt(20, 0, 0), gp_Pnt(0, -20, 30)));
}

// The angle between the side's normal and the Z axis at the point of the
// loft nearest `p`, less a right angle: 0 where the side runs along Z.
double lean_at(const g::Shape& loft, const gp_Pnt& p) {
  double best = 1e100;
  double lean = 1e100;
  for (TopExp_Explorer it(loft.occt(), TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    GeomAPI_ProjectPointOnSurf projection(p, surface);
    if (projection.NbPoints() == 0 || projection.LowerDistance() > best) {
      continue;
    }
    double u = 0;
    double v = 0;
    projection.LowerDistanceParameters(u, v);
    gp_Pnt at;
    gp_Vec du;
    gp_Vec dv;
    surface->D1(u, v, at, du, dv);
    const gp_Vec normal = du.Crossed(dv);
    if (normal.Magnitude() < 1e-12) {
      continue;
    }
    // Only the side: the caps' normals lie along Z.
    const double angle = normal.Angle(gp_Vec(0, 0, 1));
    if (std::abs(angle) < 1e-3 || std::abs(angle - kPi) < 1e-3) {
      continue;
    }
    best = projection.LowerDistance();
    lean = std::abs(angle - kPi / 2);
  }
  return lean;
}

void test_crossing_the_middle_section() {
  // The centres step sideways unevenly, so the loft leans through the
  // middle circle.
  g::LoftSpec spec = loft_of({region_at(0, round(1, 0, 0, 20)), region_at(20, round(2, 10, 0, 20)),
                              region_at(40, round(3, 30, 0, 20))});
  const ShapePtr free_loft = g::loft(spec);
  CHECK(valid(*free_loft));
  CHECK(lean_at(*free_loft, gp_Pnt(30, 0, 20)) > 1.0 * kPi / 180);
  spec.perpendicular_at = {1};
  const ShapePtr crossing = g::loft(spec);
  CHECK(valid(*crossing));
  for (int k = 0; k < 8; ++k) {
    const double a = k * kPi / 4;
    const double lean = lean_at(*crossing, gp_Pnt(10 + 20 * std::cos(a), 20 * std::sin(a), 20));
    CHECK(lean < 1e-6);
    if (lean >= 1e-6) {
      std::fprintf(stderr, "lean at %d/8 of a turn: %g rad\n", k, lean);
    }
  }
  // With a Direction end too (the interpolation with end derivatives).
  spec.start.kind = g::LoftEnd::Kind::Direction;
  const ShapePtr with_end = g::loft(spec);
  CHECK(valid(*with_end));
  CHECK(lean_at(*with_end, gp_Pnt(30, 0, 20)) < 1e-6);
}

g::PathCurve segment(const std::string& name, const gp_Pnt& a, const gp_Pnt& b) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

// The chain of lines through the points, c1, c2, ... in order.
g::LoftSection chain_through(const std::vector<gp_Pnt>& points) {
  g::LoftSection section;
  section.kind = g::LoftSection::Kind::Chain;
  for (std::size_t i = 1; i < points.size(); ++i) {
    section.chain.push_back(segment("c" + std::to_string(i), points[i - 1], points[i]));
  }
  return section;
}

g::LoftSpec sheet_of(std::vector<g::LoftSection> sections) {
  g::LoftSpec spec = loft_of(std::move(sections));
  spec.solid = false;
  return spec;
}

// Two lines a quarter turn apart; the ends (0, 0, 0) and (20, -20, 30)
// are the ones OCCT's matching pairs (80.3 mm in all against 85.1).
const gp_Pnt kA0(0, 0, 0);
const gp_Pnt kA1(40, 0, 0);
const gp_Pnt kB0(20, -20, 30);
const gp_Pnt kB1(25, 20, 30);

g::LoftSpec crossed_lines() { return sheet_of({chain_through({kA0, kA1}), chain_through({kB0, kB1})}); }

// The sheet's connection lines run between these points alone.
void check_lines(const g::LoftSpec& spec, int faces, const std::vector<std::pair<gp_Pnt, gp_Pnt>>& wanted,
                 const char* what) {
  const ShapePtr loft = g::loft(spec);
  std::printf("%s: %d faces\n", what, loft->face_count());
  CHECK(valid(*loft));
  CHECK(loft->face_count() == faces);
  const std::vector<std::vector<gp_Pnt>> lines = g::loft_connections(spec, *loft);
  CHECK(lines.size() == wanted.size());
  for (const auto& [a, b] : wanted) {
    CHECK(has_line(lines, a, b));
  }
}

void test_open_sections_by_their_ends() {
  g::LoftSpec spec = crossed_lines();
  spec.matches = {{kA0, kB0}, {kA1, kB1}};
  check_lines(spec, 1, {{kA0, kB0}, {kA1, kB1}}, "two matches at the ends");
  spec.matches = {{kA0, kB1}, {kA1, kB0}};
  check_lines(spec, 1, {{kA0, kB1}, {kA1, kB0}}, "two matches at the ends, the other way");
  spec.matches = {{kA1, kB1}};
  check_lines(spec, 1, {{kA0, kB0}, {kA1, kB1}}, "one match at an end");
  spec.matches = {{kA1, kB0}};
  check_lines(spec, 1, {{kA0, kB1}, {kA1, kB0}}, "one match at an end, the other way");
}

void test_open_sections_between_their_ends() {
  g::LoftSpec spec = crossed_lines();
  // Three quarters along the second line.
  const gp_Pnt a(10, 0, 0);
  const gp_Pnt b(23.75, 10, 30);
  spec.matches = {{a, b}};
  check_lines(spec, 2, {{kA0, kB0}, {a, b}, {kA1, kB1}}, "one match between the ends");
  spec.reverse_pairing = true;
  check_lines(spec, 2, {{kA0, kB1}, {a, b}, {kA1, kB0}}, "one match between the ends, reversed");
  // Two matches: a chain of two lines, and one line given the other way.
  const gp_Pnt given_first(50, 0, 30);
  const gp_Pnt given_last(0, 0, 30);
  g::LoftSpec two = sheet_of({chain_through({kA0, gp_Pnt(20, 0, 0), gp_Pnt(40, 10, 0)}),
                              chain_through({given_first, given_last})});
  two.matches = {{a, gp_Pnt(5, 0, 30)}, {gp_Pnt(20, 0, 0), gp_Pnt(40, 0, 30)}};
  check_lines(two, 3,
              {{kA0, given_last},
               {a, gp_Pnt(5, 0, 30)},
               {gp_Pnt(20, 0, 0), gp_Pnt(40, 0, 30)},
               {gp_Pnt(40, 10, 0), given_first}},
              "two matches between the ends");
}

void test_open_sections_through_three() {
  // The middle line given the other way round.
  g::LoftSpec spec = sheet_of({chain_through({gp_Pnt(0, 0, 0), gp_Pnt(40, 0, 0)}),
                               chain_through({gp_Pnt(40, 5, 30), gp_Pnt(0, 5, 30)}),
                               chain_through({gp_Pnt(0, 0, 60), gp_Pnt(40, 0, 60)})});
  spec.matches = {{gp_Pnt(0, 0, 0), gp_Pnt(0, 5, 30), gp_Pnt(0, 0, 60)},
                  {gp_Pnt(10, 0, 0), gp_Pnt(20, 5, 30), gp_Pnt(30, 0, 60)}};
  const ShapePtr loft = g::loft(spec);
  CHECK(valid(*loft));
  const std::vector<std::vector<gp_Pnt>> lines = g::loft_connections(spec, *loft);
  std::printf("open sections through three: %zu lines\n", lines.size());
  CHECK(lines.size() == 3);
  bool through = false;
  for (const std::vector<gp_Pnt>& points : lines) {
    for (const gp_Pnt& p : points) {
      through = through || p.Distance(gp_Pnt(20, 5, 30)) < 1e-6;
    }
  }
  CHECK(has_line(lines, gp_Pnt(10, 0, 0), gp_Pnt(30, 0, 60)));
  CHECK(through);
}

void test_ruled_through_three() {
  g::LoftSpec spec = loft_of({region_at(0, square(1, 40)), region_at(30, square(5, 40)), region_at(60, square(9, 40))});
  spec.ruled = true;
  spec.matches = {{gp_Pnt(20, 20, 0), gp_Pnt(-20, 20, 30), gp_Pnt(-20, 20, 60)},
                  {gp_Pnt(-20, 20, 0), gp_Pnt(-20, -20, 30), gp_Pnt(-20, -20, 60)}};
  const ShapePtr loft = g::loft(spec);
  CHECK(valid(*loft));
  // Four sides from each square to the next, and the caps, all named.
  CHECK(loft->face_count() == 10);
  for (int i = 0; i < loft->face_count(); ++i) {
    CHECK(!loft->face_names(i).empty());
  }
  const std::vector<std::vector<gp_Pnt>> lines = g::loft_connections(spec, *loft);
  CHECK(lines.size() == 8);
  CHECK(has_line(lines, gp_Pnt(20, 20, 0), gp_Pnt(-20, 20, 30)));
  CHECK(has_line(lines, gp_Pnt(20, -20, 0), gp_Pnt(20, 20, 30)));
  CHECK(has_line(lines, gp_Pnt(-20, 20, 30), gp_Pnt(-20, 20, 60)));
  CHECK(!has_line(lines, gp_Pnt(20, 20, 0), gp_Pnt(20, 20, 30)));
}

void test_ruled_and_closed() {
  // Squares of side 20 round the Y axis, 100 mm from it, a third of a turn
  // apart; the corner k of the first meets the corner k + 1 of the second
  // and of the third.
  const auto corner = [](int section, int k) {
    const double turn = 2 * kPi * section / 3;
    const double out = 100 + ((k % 4 == 0 || k % 4 == 3) ? 10 : -10);
    return gp_Pnt(out * std::cos(turn), k % 4 < 2 ? 10 : -10, out * std::sin(turn));
  };
  std::vector<g::LoftSection> sections;
  for (int i = 0; i < 3; ++i) {
    sections.push_back(chain_through({corner(i, 0), corner(i, 1), corner(i, 2), corner(i, 3), corner(i, 0)}));
  }
  g::LoftSpec spec = sheet_of(std::move(sections));
  spec.ruled = true;
  spec.closed = true;
  spec.matches = {{corner(0, 0), corner(1, 1), corner(2, 1)}, {corner(0, 1), corner(1, 2), corner(2, 2)}};
  const ShapePtr loft = g::loft(spec);
  CHECK(valid(*loft));
  CHECK(loft->face_count() == 12);
  const std::vector<std::vector<gp_Pnt>> lines = g::loft_connections(spec, *loft);
  CHECK(lines.size() == 12);
  for (int k = 0; k < 4; ++k) {
    CHECK(has_line(lines, corner(0, k), corner(1, k + 1)));
    CHECK(has_line(lines, corner(1, k), corner(2, k)));
    CHECK(has_line(lines, corner(2, k + 1), corner(0, k)));
  }
}

// --- Sections round a ring (mitcad#6357): the Z axis, 100 mm from it

gp_Pnt on_ring(double turn, double out, double up) {
  return gp_Pnt((100 + out) * std::cos(turn), (100 + out) * std::sin(turn), up);
}

// The region (about its own origin, x away from the axis, y along it) at
// `turn`; `turned`: its x towards the axis, so that its curves run the other
// way round.
g::LoftSection region_on_ring(double turn, const Region& region, bool turned) {
  const double x = turned ? -1 : 1;
  g::LoftSection section;
  section.frame.origin = on_ring(turn, 0, 0);
  section.frame.x_axis = gp_Dir(x * std::cos(turn), x * std::sin(turn), 0);
  section.frame.y_axis = gp_Dir(0, 0, 1);
  section.region = region;
  return section;
}

// Whether one edge of the loft runs through all the points, within
// `tolerance` of each.
bool joined(const g::Shape& loft, const std::vector<gp_Pnt>& points, double tolerance) {
  for (TopExp_Explorer it(loft.occt(), TopAbs_EDGE); it.More(); it.Next()) {
    bool all = true;
    for (const gp_Pnt& p : points) {
      const TopoDS_Shape vertex = BRepBuilderAPI_MakeVertex(p).Shape();
      BRepExtrema_DistShapeShape distance(vertex, it.Current());
      all = all && distance.IsDone() && distance.NbSolution() > 0 && distance.Value() <= tolerance;
    }
    if (all) {
      return true;
    }
  }
  return false;
}

// Squares of side 20 at `turns`, the last one drawn the other way round,
// matched at one corner, at two, and at these and the middle of a side. The
// corners follow the curves of the smooth loft through the sections, so that
// the volume is 40000 times what the curve through the sections' places on
// the unit circle sweeps (the integral of x dy - y dx).
void check_ring(const std::vector<double>& turns, bool closed, double swept, const char* what) {
  g::LoftSpec spec;
  spec.feature = "F9";
  spec.closed = closed;
  for (std::size_t i = 0; i < turns.size(); ++i) {
    spec.sections.push_back(
        region_on_ring(turns[i], square(1 + 4 * static_cast<int>(i), 20), i + 1 == turns.size()));
  }
  const auto line_at = [&turns](double out, double up) {
    std::vector<gp_Pnt> points;
    for (const double turn : turns) {
      points.push_back(on_ring(turn, out, up));
    }
    return points;
  };
  const std::vector<std::vector<gp_Pnt>> corners{line_at(10, 10), line_at(-10, 10), line_at(-10, -10),
                                                 line_at(10, -10)};
  const std::vector<std::vector<gp_Pnt>> matches{corners[0], corners[1], line_at(0, -10)};
  for (std::size_t n = 1; n <= matches.size(); ++n) {
    spec.matches.assign(matches.begin(), matches.begin() + static_cast<std::ptrdiff_t>(n));
    const ShapePtr loft = g::loft(spec);
    std::printf("%s, %zu matches: %d faces, volume %.9g\n", what, n, loft->face_count(), g::volume(*loft));
    CHECK(valid(*loft));
    const int sides = n == 3 ? 5 : 4;
    CHECK(loft->face_count() == sides + (closed ? 0 : 2));
    CHECK_NEAR_TOL(g::volume(*loft), 40000 * swept, 1e-6);
    const std::vector<std::vector<gp_Pnt>> lines = g::loft_connections(spec, *loft);
    CHECK(lines.size() == static_cast<std::size_t>(sides));
    std::vector<std::vector<gp_Pnt>> wanted = corners;
    if (n == 3) {
      wanted.push_back(matches[2]);
    }
    for (const std::vector<gp_Pnt>& points : wanted) {
      CHECK(joined(*loft, points, 1e-6));
      // A closed loft's line comes back to where it starts.
      CHECK(has_line(lines, points.front(), closed ? points.front() : points.back()));
    }
  }
}

void test_smooth_round_a_ring() {
  check_ring({0, 2 * kPi / 3, 4 * kPi / 3}, true, 189 * std::sqrt(3.0) / 80, "smooth closed ring");
  check_ring({0, kPi / 2, kPi, 3 * kPi / 2}, false, 121.0 / 30, "smooth open ring");
}

void test_rails_round_a_ring() {
  // Squares of side 20 and circles of radius 10 in turn, 60 degrees apart,
  // along the arcs through their outer, upper and inner points: the rails
  // meet the squares at the middles of their sides, so the sections are
  // matched from the rails.
  g::LoftSpec spec;
  spec.feature = "F9";
  std::vector<double> turns;
  for (int i = 0; i < 5; ++i) {
    turns.push_back(i * kPi / 3);
    const int first = 1 + 4 * i;
    spec.sections.push_back(
        region_on_ring(turns.back(), i % 2 == 0 ? square(first, 20) : round(first, 0, 0, 10), false));
  }
  const std::vector<std::pair<double, double>> places{{10, 0}, {0, 10}, {-10, 0}};
  for (const auto& [out, up] : places) {
    g::PathCurve arc;
    arc.name = "c99";
    arc.curve.kind = g::ModelCurveKind::Conic;
    arc.curve.center = gp_Pnt(0, 0, up);
    arc.curve.normal = gp_Dir(0, 0, 1);
    arc.curve.x_axis = gp_Dir(1, 0, 0);
    arc.curve.major = arc.curve.minor = 100 + out;
    arc.curve.first = turns.front();
    arc.curve.last = turns.back();
    spec.rails.push_back({arc});
  }
  const ShapePtr loft = g::loft(spec);
  std::printf("rails round a ring: %d faces, volume %.9g\n", loft->face_count(), g::volume(*loft));
  CHECK(valid(*loft));
  // Between the ring of the circle and the ring of the square.
  const double length = 100 * turns.back();
  CHECK(g::volume(*loft) > 100 * kPi * length && g::volume(*loft) < 400 * length);
  // An edge of the loft runs along each rail, between the sections too.
  for (const auto& [out, up] : places) {
    for (const double turn : turns) {
      CHECK(joined(*loft, {on_ring(turn, out, up)}, 1e-3));
      if (turn < turns.back()) {
        CHECK(joined(*loft, {on_ring(turn + kPi / 6, out, up)}, 1e-3));
      }
    }
  }
}

void test_sections_in_one_plane() {
  // The inner square off the outer one's center and drawn the other way
  // round: the way from center to center lies in their plane.
  const auto corner = [](double x, double half, int k) {
    return gp_Pnt(x + (k == 0 || k == 3 ? half : -half), k < 2 ? half : -half, 0);
  };
  std::vector<gp_Pnt> outer;
  std::vector<gp_Pnt> inner;
  std::vector<std::pair<gp_Pnt, gp_Pnt>> wanted;
  for (int k = 0; k <= 4; ++k) {
    outer.push_back(corner(0, 20, k % 4));
    inner.push_back(corner(5, 5, (4 - k) % 4));
    if (k < 4) {
      wanted.emplace_back(corner(0, 20, k), corner(5, 5, k));
    }
  }
  g::LoftSpec spec = sheet_of({chain_through(outer), chain_through(inner)});
  spec.matches = {{wanted[0].first, wanted[0].second}};
  check_lines(spec, 4, wanted, "sections in one plane");
}

// A square ring: 40 mm outside, the opening 10 mm, c<first>.. outside and
// c<first + 4>.. round the opening.
Region square_ring(int first) {
  Region region = square(first, 40);
  region.loops.push_back(square(first + 4, 10).loops.front());
  return region;
}

// The outside turned a quarter from z0 to z1 with the opening straight, and
// both turned: the lines, and the straight opening's volume cut out.
void check_openings(const g::LoftSpec& two, double z0, double z1, const char* what) {
  g::LoftSpec outlines = loft_of({region_at(z0, square(1, 40)), region_at(z1, square(5, 40))});
  outlines.matches = {{gp_Pnt(20, 20, z0), gp_Pnt(-20, 20, z1)}, {gp_Pnt(-20, 20, z0), gp_Pnt(-20, -20, z1)}};
  const double outside = g::volume(*g::loft(outlines));
  g::LoftSpec spec = two;
  spec.matches = outlines.matches;
  const ShapePtr straight = g::loft(spec);
  std::printf("%s: volume %.9g of %.9g\n", what, g::volume(*straight), outside);
  CHECK(valid(*straight));
  CHECK_NEAR_TOL(g::volume(*straight), outside - 100 * (z1 - z0), 1e-6);
  std::vector<std::vector<gp_Pnt>> lines = g::loft_connections(spec, *straight);
  CHECK(has_line(lines, gp_Pnt(20, 20, z0), gp_Pnt(-20, 20, z1)));
  CHECK(has_line(lines, gp_Pnt(5, 5, z0), gp_Pnt(5, 5, z1)));
  spec.matches.push_back({gp_Pnt(5, 5, z0), gp_Pnt(-5, 5, z1)});
  spec.matches.push_back({gp_Pnt(-5, 5, z0), gp_Pnt(-5, -5, z1)});
  const ShapePtr turned = g::loft(spec);
  CHECK(valid(*turned));
  lines = g::loft_connections(spec, *turned);
  CHECK(has_line(lines, gp_Pnt(20, 20, z0), gp_Pnt(-20, 20, z1)));
  CHECK(has_line(lines, gp_Pnt(5, 5, z0), gp_Pnt(-5, 5, z1)));
  spec.matches = {{gp_Pnt(20, 20, z0), gp_Pnt(5, 5, z1)}};
  CHECK(throws_with([&] { g::loft(spec); },
                    "matching point 1 joins the outer outline of one profile to the opening of the other"));
  // The numbers are the matches' own, not those among the opening's.
  spec.matches = {{gp_Pnt(20, 20, z0), gp_Pnt(20, 20, z1)},
                  {gp_Pnt(5, 5, z0), gp_Pnt(5, 5, z1)},
                  {gp_Pnt(5, 5, z0), gp_Pnt(-5, 5, z1)}};
  CHECK(throws_with([&] { g::loft(spec); }, "matching points 2 and 3 are at the same place on the first profile"));
}

void test_openings() {
  check_openings(loft_of({region_at(0, square_ring(1)), region_at(30, square_ring(11))}), 0, 30, "hollow loft");
  // Keep Opening: the facing ends of two square tubes.
  const auto tube = [](const std::string& feature, double from, double to) {
    g::ExtrudeSpec spec;
    spec.feature = feature;
    spec.regions = {square_ring(1)};
    spec.start = from;
    spec.end = to;
    return g::extrude(spec);
  };
  const auto face = [](const ShapePtr& body, const std::string& name) {
    g::LoftSection section;
    section.kind = g::LoftSection::Kind::Face;
    section.body = body;
    section.face = name;
    return section;
  };
  const std::string key = square_ring(1).name;
  g::LoftSpec spec = loft_of({face(tube("F1", 0, 10), g::face_name("F1", "end", key)),
                              face(tube("F2", 40, 50), g::face_name("F2", "start", key))});
  spec.keep_opening = true;
  check_openings(spec, 10, 40, "keep opening");
}

// A quadratic Bezier rail.
g::Path bent_rail(const gp_Pnt& a, const gp_Pnt& middle, const gp_Pnt& b) {
  g::PathCurve piece;
  piece.name = "c9";
  piece.curve.kind = g::ModelCurveKind::BSpline;
  piece.curve.degree = 2;
  piece.curve.poles = {a, middle, b};
  piece.curve.knots = {0, 0, 0, 1, 1, 1};
  return {piece};
}

void test_crossing_along_rails() {
  // Both rails run straight up at the middle circle, 26 mm out.
  g::LoftSpec spec = loft_of({region_at(0, round(1, 0, 0, 20)), region_at(20, round(2, 0, 0, 26)),
                              region_at(40, round(3, 0, 0, 20))});
  for (const double side : {1.0, -1.0}) {
    spec.rails.push_back(bent_rail(gp_Pnt(20 * side, 0, 0), gp_Pnt(32 * side, 0, 20), gp_Pnt(20 * side, 0, 40)));
  }
  spec.perpendicular_at = {1};
  const ShapePtr crossing = g::loft(spec);
  CHECK(valid(*crossing));
  for (int k = 0; k < 8; ++k) {
    const double a = k * kPi / 4;
    const double lean = lean_at(*crossing, gp_Pnt(26 * std::cos(a), 26 * std::sin(a), 20));
    CHECK(lean < 1e-6);
    if (lean >= 1e-6) {
      std::fprintf(stderr, "along rails, lean at %d/8 of a turn: %g rad\n", k, lean);
    }
  }
  // Rails bent lower down lean inwards at the middle circle, which they meet
  // at t = (sqrt(5) - 1) / 2 of their way.
  const double t = (std::sqrt(5.0) - 1) / 2;
  spec.sections[1] = region_at(20, round(2, 0, 0, 20 + 24 * t * (1 - t)));
  spec.rails.clear();
  for (const double side : {1.0, -1.0}) {
    spec.rails.push_back(bent_rail(gp_Pnt(20 * side, 0, 0), gp_Pnt(32 * side, 0, 10), gp_Pnt(20 * side, 0, 40)));
  }
  CHECK(throws_with([&] { g::loft(spec); }, "the first rail crosses the second profile "));
  CHECK(throws_with([&] { g::loft(spec); }, "at right angles only where every rail does"));
  // Without the crossing the rails are followed as ever.
  spec.perpendicular_at.clear();
  CHECK(valid(*g::loft(spec)));
}

void test_open_refusals() {
  g::LoftSpec spec = crossed_lines();
  spec.matches = {{kA0, gp_Pnt(23.75, 10, 30)}};
  CHECK(throws_with([&] { g::loft(spec); },
                    "matching point 1 is at an end of the first section and between the ends of the second section"));
  // Beside a point section the sections keep their places.
  g::LoftSpec pointed =
      sheet_of({g::LoftSection(), chain_through({kA0, kA1}), chain_through({kB0, kB1})});
  pointed.sections.front().kind = g::LoftSection::Kind::Point;
  pointed.sections.front().point = gp_Pnt(20, 0, -30);
  pointed.matches = {{gp_Pnt(20, 0, -30), kA0, gp_Pnt(23.75, 10, 30)}};
  CHECK(throws_with([&] { g::loft(pointed); },
                    "matching point 1 is at an end of the second section and between the ends of the last section"));
  spec.matches = {{kA0, kB0}, {gp_Pnt(10, 0, 0), kB1}, {gp_Pnt(20, 0, 0), gp_Pnt(23.75, 10, 30)}};
  CHECK(throws_with([&] { g::loft(spec); },
                    "the matching points lie in another order along the second section than along the first section"));
}

void test_refusals() {
  const g::LoftSpec two = loft_of({region_at(0, square(1, 40)), region_at(30, square(5, 40))});
  // Off its section.
  g::LoftSpec off = two;
  off.matches = {{gp_Pnt(20, 20, 0), gp_Pnt(0, 0, 30)}};
  CHECK(throws_with([&] { g::loft(off); }, "matching point 1 does not lie on the second profile"));
  // In another order round the second square than round the first.
  g::LoftSpec crossed = two;
  crossed.matches = {{gp_Pnt(20, 20, 0), gp_Pnt(20, 20, 30)},
                     {gp_Pnt(-20, 20, 0), gp_Pnt(20, -20, 30)},
                     {gp_Pnt(-20, -20, 0), gp_Pnt(-20, 20, 30)}};
  CHECK(throws_with([&] { g::loft(crossed); }, "the matching points lie in another order round"));
  // Rails match the sections themselves.
  g::LoftSpec railed = two;
  railed.matches = {{gp_Pnt(20, 20, 0), gp_Pnt(20, 20, 30)}};
  g::PathCurve rail;
  rail.name = "c9";
  rail.curve.kind = g::ModelCurveKind::Line;
  rail.curve.start = gp_Pnt(20, 20, 0);
  rail.curve.end = gp_Pnt(20, 20, 30);
  railed.rails = {{rail}};
  CHECK(throws_with([&] { g::loft(railed); }, "by its rails or by matching points, not both"));
  // Crossing the first section, and a ruled loft crossing one.
  g::LoftSpec three = loft_of({region_at(0, round(1, 0, 0, 20)), region_at(20, round(2, 10, 0, 20)),
                               region_at(40, round(3, 30, 0, 20))});
  three.perpendicular_at = {0};
  CHECK(throws_with([&] { g::loft(three); }, "only an inner section is crossed at right angles"));
  three.perpendicular_at = {1};
  three.ruled = true;
  CHECK(throws_with([&] { g::loft(three); }, "crosses none at right angles"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(loft_matching) {
  test::guarded("squares as they are", test::test_squares_as_they_are);
  test::guarded("squares a quarter turn", test::test_squares_a_quarter_turn);
  test::guarded("circle to a side of a square", test::test_circle_to_a_side_of_a_square);
  test::guarded("crossing the middle section", test::test_crossing_the_middle_section);
  test::guarded("open sections by their ends", test::test_open_sections_by_their_ends);
  test::guarded("open sections between their ends", test::test_open_sections_between_their_ends);
  test::guarded("open sections through three", test::test_open_sections_through_three);
  test::guarded("ruled through three", test::test_ruled_through_three);
  test::guarded("ruled and closed", test::test_ruled_and_closed);
  test::guarded("smooth round a ring", test::test_smooth_round_a_ring);
  test::guarded("rails round a ring", test::test_rails_round_a_ring);
  test::guarded("sections in one plane", test::test_sections_in_one_plane);
  test::guarded("openings", test::test_openings);
  test::guarded("crossing along rails", test::test_crossing_along_rails);
  test::guarded("refusals", test::test_refusals);
  test::guarded("open refusals", test::test_open_refusals);
  if (test::failures == 0) {
    std::puts("test_loft_matching: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
