// SPDX-License-Identifier: MIT
// Surface sweeps of curves round a closed path from any place of the curves
// on it (mitcad#7001). From a place past the path's start point the sweep
// stopped at that point: curves at 0.75 of the path swept once round it
// covered its last quarter only. An open and a closed chain are swept once
// round and half round a circle (one curve) and a slot (two lines and two
// half circles, begun in the middle of a line), from the path's start point
// and from 0.75 of it: the walls have the area the law gives, the same from
// both places, and once round they close. A sweep both ways runs on over the
// start too. Along an open path the sweep still ends at the path's end.

#include <cstddef>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kTurn = 2.0 * kPi;
constexpr double kRadius = 20.0; // the circle's and the slot's ends'
constexpr double kHalfLine = 20.0; // half a line of the slot
constexpr double kTube = 3.0; // the closed chain's radius
constexpr double kClose = 1e-4; // relative

PathCurve line(const std::string& name, const gp_Pnt& a, const gp_Pnt& b) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

// A circular arc of `turn` about `normal` from the direction `x` on; a whole
// turn is a closed curve.
PathCurve arc(const std::string& name, const gp_Pnt& center, const gp_Dir& normal, const gp_Dir& x, double radius,
              double turn) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::Conic;
  piece.curve.center = center;
  piece.curve.normal = normal;
  piece.curve.x_axis = x;
  piece.curve.major = radius;
  piece.curve.minor = radius;
  piece.curve.first = 0.0;
  piece.curve.last = turn;
  piece.curve.closed = turn >= kTurn;
  return piece;
}

// A place on a path: its point, the way out of the path's turns and the way
// the path runs there.
struct Place {
  gp_Pnt point;
  gp_Dir out;
  gp_Dir along;
};

struct Ring {
  const char* what;
  Path path;
  double length;
  Place start;          // the path's start point
  Place three_quarters; // 0.75 of the path from it
};

const gp_Dir kUp(0, 0, 1);

// Both rings run counter-clockwise in the xy plane from (0, -kRadius, 0).
Ring circle_loop() {
  return {"circle",
          {arc("p1", gp_Pnt(0, 0, 0), kUp, gp_Dir(0, -1, 0), kRadius, kTurn)},
          kTurn * kRadius,
          {gp_Pnt(0, -kRadius, 0), gp_Dir(0, -1, 0), gp_Dir(1, 0, 0)},
          {gp_Pnt(-kRadius, 0, 0), gp_Dir(-1, 0, 0), gp_Dir(0, -1, 0)}};
}

Ring slot_loop() {
  const double a = kHalfLine;
  const double r = kRadius;
  return {"slot",
          {line("p1", gp_Pnt(0, -r, 0), gp_Pnt(a, -r, 0)),
           arc("p2", gp_Pnt(a, 0, 0), kUp, gp_Dir(0, -1, 0), r, kPi),
           line("p3", gp_Pnt(a, r, 0), gp_Pnt(-a, r, 0)),
           arc("p4", gp_Pnt(-a, 0, 0), kUp, gp_Dir(0, 1, 0), r, kPi),
           line("p5", gp_Pnt(-a, -r, 0), gp_Pnt(0, -r, 0))},
          4.0 * a + kTurn * r,
          {gp_Pnt(0, -r, 0), gp_Dir(0, -1, 0), gp_Dir(1, 0, 0)},
          {gp_Pnt(-a - r, 0, 0), gp_Dir(-1, 0, 0), gp_Dir(0, -1, 0)}};
}

// The open chain: a line from 1 to 3 out of the path and one 2 up from its
// end.
Path open_chain(const Place& place) {
  const gp_Pnt a = place.point.Translated(gp_Vec(place.out) * 1.0);
  const gp_Pnt b = place.point.Translated(gp_Vec(place.out) * 3.0);
  const gp_Pnt c = b.Translated(gp_Vec(kUp) * 2.0);
  return {line("c1", a, b), line("c2", b, c)};
}

// The closed chain: a circle about the path.
Path closed_chain(const Place& place) {
  return {arc("c3", place.point, place.along, place.out, kTube, kTurn)};
}

// What a chain sweeps along `length` of a path that turns by `turn`, the
// chain on the outside of the turn: at `d` out of the path it runs
// length + d turn.
double open_area(double length, double turn) { return 4.0 * length + 10.0 * turn; }
double closed_area(double length) { return kTurn * kTube * length; }

double area_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape.occt(), props);
  return props.Mass();
}

// The length of the edges only one face's boundary runs along, once: the
// sheet's open boundary.
double boundary_of(const Shape& shape) {
  std::vector<std::pair<TopoDS_Edge, int>> uses;
  for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More(); f.Next()) {
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      bool known = false;
      for (auto& [other, count] : uses) {
        if (other.IsSame(edge)) {
          ++count;
          known = true;
          break;
        }
      }
      if (!known) {
        uses.emplace_back(edge, 1);
      }
    }
  }
  double length = 0.0;
  for (const auto& [edge, count] : uses) {
    if (count == 1) {
      GProp_GProps props;
      BRepGProp::LinearProperties(edge, props);
      length += props.Mass();
    }
  }
  return length;
}

// Whether every face is named after one of the chain's curves.
bool sides_named(const Shape& shape, const Path& chain) {
  std::size_t faces = 0;
  for (const PathCurve& curve : chain) {
    const std::size_t own = shape.find_faces("F7:side(" + curve.name + ")").size();
    if (own == 0) {
      return false;
    }
    faces += own;
  }
  return faces == static_cast<std::size_t>(shape.face_count());
}

ShapePtr swept(const std::string& what, const Path& chain, const Path& path, const Place& place, double onwards,
               double back) {
  // (On the standard error, so that failed checks come after the case's
  // name.)
  std::fprintf(stderr, "case: %s\n", what.c_str());
  try {
    return sweep_sheet("F7", {chain}, path, gp_Pln(place.point, place.along), onwards, back,
                       SweepOrientation::Perpendicular);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what.c_str(), error.what());
  }
  return nullptr;
}

void check_round(const Ring& loop, double part) {
  const double length = part * loop.length;
  const double turn = part * kTurn;
  const bool whole = part == 1.0;
  const std::string run = std::string(whole ? " once" : " half") + " round a " + loop.what;
  std::vector<double> open_areas;
  std::vector<double> closed_areas;
  for (const bool at_start : {true, false}) {
    const Place& place = at_start ? loop.start : loop.three_quarters;
    const std::string from = at_start ? " from its start" : " from 0.75 of it";
    {
      const Path chain = open_chain(place);
      const ShapePtr sheet = swept("an open chain" + run + from, chain, loop.path, place, part, 0.0);
      CHECK(sheet != nullptr);
      if (sheet) {
        open_areas.push_back(area_of(*sheet));
        CHECK_NEAR_TOL(open_areas.back(), open_area(length, turn), kClose);
        // The chain's two ends run 1 and 3 out of the path; the chain
        // itself (4 long) bounds the walls only where they do not close.
        CHECK_NEAR_TOL(boundary_of(*sheet), 2.0 * length + 4.0 * turn + (whole ? 0.0 : 2.0 * 4.0), kClose);
        CHECK(sides_named(*sheet, chain));
      }
    }
    {
      const Path chain = closed_chain(place);
      const ShapePtr sheet = swept("a closed chain" + run + from, chain, loop.path, place, part, 0.0);
      CHECK(sheet != nullptr);
      if (sheet) {
        closed_areas.push_back(area_of(*sheet));
        CHECK_NEAR_TOL(closed_areas.back(), closed_area(length), kClose);
        CHECK_NEAR_TOL(boundary_of(*sheet), whole ? 0.0 : 2.0 * kTurn * kTube, kClose);
        CHECK(sides_named(*sheet, chain));
      }
    }
  }
  for (const std::vector<double>& areas : {open_areas, closed_areas}) {
    CHECK(areas.size() == 2);
    if (areas.size() == 2) {
      CHECK_NEAR_TOL(areas[1], areas[0], kClose);
    }
  }
}

void test_once_round() {
  for (const Ring& loop : {circle_loop(), slot_loop()}) {
    check_round(loop, 1.0);
  }
}

void test_half_round() {
  for (const Ring& loop : {circle_loop(), slot_loop()}) {
    check_round(loop, 0.5);
  }
}

// Half round each way from 0.75: the way on runs over the start, the way
// back does not.
void test_both_ways() {
  const Ring loop = slot_loop();
  const Path chain = open_chain(loop.three_quarters);
  const ShapePtr sheet =
      swept("an open chain half round a slot each way from 0.75", chain, loop.path, loop.three_quarters, 0.5, 0.5);
  CHECK(sheet != nullptr);
  if (sheet) {
    CHECK_NEAR_TOL(area_of(*sheet), open_area(loop.length, kTurn), kClose);
    CHECK(sides_named(*sheet, chain));
  }
}

// Along an open path (the slot's first three curves) the sweep ends at the
// path's end, from its start and from the middle of its arc.
void test_open_path() {
  const Ring loop = slot_loop();
  const Path path(loop.path.begin(), loop.path.begin() + 3);
  const double arc_length = kPi * kRadius;
  {
    const Path chain = open_chain(loop.start);
    const ShapePtr sheet = swept("an open path from its start", chain, path, loop.start, 1.0, 0.0);
    CHECK(sheet != nullptr);
    if (sheet) {
      CHECK_NEAR_TOL(area_of(*sheet), open_area(3.0 * kHalfLine + arc_length, kPi), kClose);
      CHECK(sheet->face_count() == 6);
    }
  }
  {
    const Place middle{gp_Pnt(kHalfLine + kRadius, 0, 0), gp_Dir(1, 0, 0), gp_Dir(0, 1, 0)};
    const Path chain = open_chain(middle);
    const ShapePtr sheet = swept("an open path from its arc's middle", chain, path, middle, 1.0, 0.0);
    CHECK(sheet != nullptr);
    if (sheet) {
      CHECK_NEAR_TOL(area_of(*sheet), open_area(2.0 * kHalfLine + arc_length / 2.0, kPi / 2.0), kClose);
      CHECK(sheet->face_count() == 4);
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(surface_sweep_closed_path) {
  mitcad::geometry::enable_input_checks(true);
  test::guarded("once round", test::test_once_round);
  test::guarded("half round", test::test_half_round);
  test::guarded("both ways", test::test_both_ways);
  test::guarded("open path", test::test_open_path);
  for (const std::string& change : mitcad::geometry::input_changes()) {
    std::fprintf(stderr, "an input changed: %s\n", change.c_str());
    ++test::failures;
  }
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("surface sweep closed path: all checks passed\n");
  return 0;
}
