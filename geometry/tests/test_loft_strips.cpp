// SPDX-License-Identifier: MIT
// Lofts of thin curved strips (mitcad#7369, GitHub mitcad/Mitcad#2037): one
// side of a harp's body, a narrow piece of a D-shaped rim on each of three
// planes, smaller and more tilted from one to the next, no two sketches with
// the same axes. The centre of such a strip lies beside it, so the kernel's
// matching from the centres failed with its own words, refused the strips
// or paired a corner of one with the middle of another's rim.
//
// Each case is lofted through the three and from the smallest to the
// middle: every corner meets its own one, on one line of the loft that runs
// through the middle strip's corner, and the outer side is one surface that
// neither folds nor creases. The same loft with those corners given as
// matching points has the same volume.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Surface.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;
constexpr double kFrom = 50.0 * kPi / 180.0;
constexpr double kTo = 130.0 * kPi / 180.0;

g::Segment line(const std::string& name, const gp_Pnt2d& a, const gp_Pnt2d& b) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Line;
  s.start = a;
  s.end = b;
  return s;
}

g::Segment arc(const std::string& name, const gp_Pnt2d& center, double radius, double from, double to) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Arc;
  s.center = center;
  s.radius = radius;
  s.start_angle = from;
  s.end_angle = to;
  return s;
}

// How a strip differs from the plain one of two arcs and two short ends.
struct Kind {
  bool split = false; // the outer rim in two arcs of one circle
  bool bent = false;  // an end of two segments, a fifth corner
};

struct Strip {
  g::LoftSection section;
  std::array<gp_Pnt, 4> corners; // the outer rim's ends, the inner rim's ends
  gp_Pnt split;                  // on the outer rim, where Kind::split cuts it
};

// Strip i of three (the lower, the middle and the upper one): on a plane
// tilted about the x axis, its sketch turned in the plane and its curves
// turned back, so that only the sketch's axes differ.
Strip strip(int i, const Kind& kind) {
  const std::array<double, 3> radii{200.0, 127.0, 43.0};
  const std::array<double, 3> widths{8.0, 6.0, 4.0};
  const std::array<double, 3> tilts{0.0, 10.0, 22.0};
  const std::array<double, 3> turns{0.0, 90.0, -35.0};
  const std::array<gp_Pnt, 3> origins{gp_Pnt(0, 0, 0), gp_Pnt(0, 60, 500), gp_Pnt(0, 90, 900)};
  const auto n = static_cast<std::size_t>(i);
  const double tilt = tilts[n] * kPi / 180.0;
  const double turn = turns[n] * kPi / 180.0;
  const gp_Vec x(1, 0, 0);
  const gp_Vec y(0, std::cos(tilt), std::sin(tilt));
  Strip made;
  g::Frame& frame = made.section.frame;
  frame.origin = origins[n];
  frame.x_axis = gp_Dir(x * std::cos(turn) + y * std::sin(turn));
  frame.y_axis = gp_Dir(y * std::cos(turn) - x * std::sin(turn));
  // The inner rim about a point further on, so that the strip tapers.
  const double outer = radii[n];
  const double inner = outer - widths[n];
  const double from = kFrom - turn;
  const double to = kTo - turn;
  const gp_Pnt2d middle(0, 0);
  const gp_Pnt2d beside(0.2 * widths[n] * std::cos(turn), -0.2 * widths[n] * std::sin(turn));
  const auto at = [](const gp_Pnt2d& c, double r, double a) {
    return gp_Pnt2d(c.X() + r * std::cos(a), c.Y() + r * std::sin(a));
  };
  const gp_Pnt2d a = at(middle, outer, from);
  const gp_Pnt2d b = at(middle, outer, to);
  const gp_Pnt2d c = at(beside, inner, to);
  const gp_Pnt2d d = at(beside, inner, from);
  g::Loop loop;
  const double cut = from + 0.4 * (to - from);
  if (kind.split) {
    loop.segments.push_back(arc("c1", middle, outer, from, cut));
    loop.segments.push_back(arc("c5", middle, outer, cut, to));
  } else {
    loop.segments.push_back(arc("c1", middle, outer, from, to));
  }
  if (kind.bent) {
    // Out along the rim by a tenth of the width.
    const double out = 0.1 * widths[n];
    const gp_Pnt2d bend((b.X() + c.X()) / 2 - out * std::sin(to), (b.Y() + c.Y()) / 2 + out * std::cos(to));
    loop.segments.push_back(line("c2", b, bend));
    loop.segments.push_back(line("c6", bend, c));
  } else {
    loop.segments.push_back(line("c2", b, c));
  }
  loop.segments.push_back(arc("c3", beside, inner, from, to));
  loop.segments.push_back(line("c4", d, a));
  made.section.region.name = "r{c1}";
  made.section.region.loops = {loop};
  const auto placed = [&frame](const gp_Pnt2d& p) {
    return frame.origin.Translated(gp_Vec(frame.x_axis) * p.X() + gp_Vec(frame.y_axis) * p.Y());
  };
  made.corners = {placed(a), placed(b), placed(c), placed(d)};
  made.split = placed(at(middle, outer, cut));
  return made;
}

g::LoftSpec loft_of(const std::vector<Strip>& strips, bool merge) {
  g::LoftSpec spec;
  spec.feature = "F9";
  spec.merge_tangent = merge;
  for (const Strip& s : strips) {
    spec.sections.push_back(s.section);
  }
  return spec;
}

double away(const TopoDS_Shape& shape, const gp_Pnt& p) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), shape);
  return distance.IsDone() && distance.NbSolution() > 0 ? distance.Value() : 1.0e100;
}

double volume(const g::Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

int count_of(const g::Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// Every corner of the first strip runs to the same corner of the last, along
// one edge of the loft or, on a ruled loft, along one per span.
void check_corners(const g::Shape& loft, const std::vector<Strip>& strips, bool per_span) {
  for (std::size_t c = 0; c < 4; ++c) {
    const std::size_t step = per_span ? 1 : strips.size() - 1;
    for (std::size_t i = 0; i + step < strips.size(); i += step) {
      const gp_Pnt& p = strips[i].corners[c];
      const gp_Pnt& q = strips[i + step].corners[c];
      bool found = false;
      for (TopExp_Explorer it(loft.occt(), TopAbs_EDGE); it.More() && !found; it.Next()) {
        TopoDS_Vertex v1;
        TopoDS_Vertex v2;
        TopExp::Vertices(TopoDS::Edge(it.Current()), v1, v2);
        const gp_Pnt a = BRep_Tool::Pnt(v1);
        const gp_Pnt b = BRep_Tool::Pnt(v2);
        if (std::min(a.Distance(p) + b.Distance(q), a.Distance(q) + b.Distance(p)) > 1.0e-5) {
          continue;
        }
        found = true;
        for (std::size_t k = i; k <= i + step; ++k) {
          found = found && away(it.Current(), strips[k].corners[c]) < 1.0e-5;
        }
      }
      CHECK(found);
    }
  }
}

gp_Dir normal_at(const occ::handle<Geom_Surface>& surface, double u, double v) {
  gp_Pnt p;
  gp_Vec du;
  gp_Vec dv;
  surface->D1(u, v, p, du, dv);
  return gp_Dir(du.Crossed(dv));
}

// The side through a point of the outer rim: its normal turns by no more
// than a few degrees from one place to the next, all over it.
void check_smooth(const g::Shape& loft, const gp_Pnt& on_rim) {
  occ::handle<Geom_Surface> outer;
  for (TopExp_Explorer it(loft.occt(), TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane && away(face, on_rim) < 1.0e-4) {
      outer = BRep_Tool::Surface(face);
    }
  }
  CHECK(!outer.IsNull());
  if (outer.IsNull()) {
    return;
  }
  double u0 = 0;
  double u1 = 0;
  double v0 = 0;
  double v1 = 0;
  outer->Bounds(u0, u1, v0, v1);
  constexpr int kSteps = 60;
  double most = 0.0;
  const auto at = [&](int i, int j) {
    return normal_at(outer, u0 + (u1 - u0) * i / kSteps, v0 + (v1 - v0) * j / kSteps);
  };
  for (int i = 0; i < kSteps; ++i) {
    for (int j = 0; j < kSteps; ++j) {
      const gp_Dir here = at(i, j);
      most = std::max({most, here.Angle(at(i + 1, j)), here.Angle(at(i, j + 1))});
    }
  }
  // The rim's 80 degrees over 60 steps are 1.3 each.
  CHECK(most < 4.0 * kPi / 180.0);
}

void check_loft(const std::vector<Strip>& strips, int sides) {
  g::LoftSpec spec = loft_of(strips, true);
  const ShapePtr loft = g::loft(spec);
  CHECK(BRepCheck_Analyzer(loft->occt()).IsValid());
  CHECK(count_of(*loft, TopAbs_SOLID) == 1);
  CHECK(count_of(*loft, TopAbs_FACE) == sides + 2);
  CHECK(volume(*loft) > 0.0);
  check_corners(*loft, strips, false);
  check_smooth(*loft, strips.front().split);
  // The corners given as matching points: the same loft.
  for (std::size_t c = 0; c < 4; ++c) {
    std::vector<gp_Pnt> match;
    for (const Strip& s : strips) {
      match.push_back(s.corners[c]);
    }
    spec.matches.push_back(match);
  }
  const double matched = volume(*g::loft(spec));
  CHECK(std::abs(volume(*loft) - matched) < 1.0e-3 * matched);
}

void test_strips() {
  const Kind plain{};
  Kind split;
  split.split = true;
  Kind bent;
  bent.bent = true;
  // As many edges each; a rim split where it runs on smoothly, joined by
  // Merge; a fifth corner at the upper strip's end.
  check_loft({strip(0, plain), strip(1, plain), strip(2, plain)}, 4);
  check_loft({strip(0, plain), strip(1, split), strip(2, plain)}, 4);
  check_loft({strip(0, plain), strip(1, split), strip(2, bent)}, 5);
  check_loft({strip(2, plain), strip(1, plain)}, 4);
  check_loft({strip(2, bent), strip(1, split)}, 5);
}

// Tangent Edges: Keep, the lower rim alone split: the others are cut as far
// along, and the two sides beside the cut are tangent all along it.
void test_kept_split() {
  Kind split;
  split.split = true;
  const std::vector<Strip> strips{strip(0, split), strip(1, Kind()), strip(2, Kind())};
  const ShapePtr loft = g::loft(loft_of(strips, false));
  CHECK(BRepCheck_Analyzer(loft->occt()).IsValid());
  CHECK(count_of(*loft, TopAbs_FACE) == 7);
  check_corners(*loft, strips, false);
  std::vector<occ::handle<Geom_Surface>> beside;
  for (TopExp_Explorer it(loft->occt(), TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane && away(face, strips.front().split) < 1.0e-5) {
      beside.push_back(BRep_Tool::Surface(face));
    }
  }
  CHECK(beside.size() == 2);
  if (beside.size() != 2) {
    return;
  }
  // The line between them: the first side's end that starts at the cut.
  double u0 = 0;
  double u1 = 0;
  double v0 = 0;
  double v1 = 0;
  beside[0]->Bounds(u0, u1, v0, v1);
  const double u = beside[0]->Value(u0, v0).Distance(strips.front().split) < 1.0e-4 ? u0 : u1;
  double most = 0.0;
  for (int k = 0; k <= 20; ++k) {
    const double v = v0 + (v1 - v0) * k / 20;
    GeomAPI_ProjectPointOnSurf projection(beside[0]->Value(u, v), beside[1]);
    CHECK(projection.NbPoints() > 0);
    if (projection.NbPoints() == 0) {
      return;
    }
    CHECK(projection.LowerDistance() < 1.0e-5);
    double pu = 0;
    double pv = 0;
    projection.LowerDistanceParameters(pu, pv);
    const double angle = normal_at(beside[0], u, v).Angle(normal_at(beside[1], pu, pv));
    most = std::max(most, std::min(angle, kPi - angle));
  }
  CHECK(most < 1.0e-3);
}

void test_surface_and_ruled() {
  Kind bent;
  bent.bent = true;
  const std::vector<Strip> strips{strip(0, Kind()), strip(1, Kind()), strip(2, bent)};
  g::LoftSpec spec = loft_of(strips, true);
  spec.solid = false;
  const ShapePtr sheet = g::loft(spec);
  CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
  CHECK(count_of(*sheet, TopAbs_SOLID) == 0);
  CHECK(count_of(*sheet, TopAbs_FACE) == 5);
  check_corners(*sheet, strips, false);
  check_smooth(*sheet, strips.front().split);
  spec.solid = true;
  spec.ruled = true;
  const ShapePtr ruled = g::loft(spec);
  CHECK(BRepCheck_Analyzer(ruled->occt()).IsValid());
  CHECK(count_of(*ruled, TopAbs_SOLID) == 1);
  check_corners(*ruled, strips, true);
}

// A Surface Loft of curves: polygons as thin and as bent, one with a corner
// more, through loft_sheet.
void test_curves() {
  const auto chain = [](double z, double size, bool extra) {
    std::vector<gp_Pnt> points;
    const double inner = size * 0.95;
    for (const double a : {50.0, 90.0, 130.0}) {
      points.emplace_back(size * std::cos(a * kPi / 180.0), size * std::sin(a * kPi / 180.0), z);
    }
    if (extra) {
      points.emplace_back(0.98 * size * std::cos(131.0 * kPi / 180.0), 0.98 * size * std::sin(131.0 * kPi / 180.0), z);
    }
    for (const double a : {130.0, 90.0, 50.0}) {
      points.emplace_back(inner * std::cos(a * kPi / 180.0), inner * std::sin(a * kPi / 180.0), z);
    }
    g::Path path;
    for (std::size_t k = 0; k < points.size(); ++k) {
      g::PathCurve piece;
      piece.name = "c" + std::to_string(k + 1);
      piece.curve.kind = g::ModelCurveKind::Line;
      piece.curve.start = points[k];
      piece.curve.end = points[(k + 1) % points.size()];
      path.push_back(piece);
    }
    return path;
  };
  const ShapePtr sheet =
      g::loft_sheet("F9", {chain(0, 200, false), chain(500, 130, true), chain(900, 60, false)}, false, false, true);
  CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
  CHECK(count_of(*sheet, TopAbs_FACE) == 7);
}

// A circle, a dart whose notch lies at its own centre and a circle: no
// corner on the circles to match, and no way from the dart's centre through
// its notch.
void test_refusal() {
  const auto lengths = [](double tip) {
    return std::hypot(10.0, 5.0) * 5.0 - std::hypot(10.0, 5.0 + tip) * (tip - 5.0);
  };
  double low = 5.0;
  double high = 20.0;
  for (int k = 0; k < 200; ++k) {
    const double middle = (low + high) / 2;
    (lengths(middle) > 0.0 ? low : high) = middle;
  }
  const gp_Pnt2d notch(0, 0);
  const gp_Pnt2d left(-10, 5);
  const gp_Pnt2d tip(0, -low);
  const gp_Pnt2d right(10, 5);
  g::LoftSection dart;
  dart.frame.origin = gp_Pnt(0, 0, 20);
  dart.region.name = "r{c1}";
  dart.region.loops = {g::Loop{{line("c1", notch, left), line("c2", left, tip), line("c3", tip, right),
                                line("c4", right, notch)}}};
  g::LoftSpec spec;
  spec.feature = "F9";
  for (const double z : {0.0, 20.0, 40.0}) {
    if (z == 20.0) {
      spec.sections.push_back(dart);
      continue;
    }
    g::Segment round;
    round.name = "c1";
    round.kind = g::SegmentKind::Circle;
    round.center = gp_Pnt2d(0, 0);
    round.radius = 10;
    g::LoftSection circle;
    circle.frame.origin = gp_Pnt(0, 0, z);
    circle.region.name = "r{c1}";
    circle.region.loops = {g::Loop{{round}}};
    spec.sections.push_back(circle);
  }
  CHECK(throws_with([&] { g::loft(spec); },
                    "the first profile and the second profile could not be matched with each other; add matching "
                    "points to say which places on them meet"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(loft_strips) {
  test::guarded("strips", test::test_strips);
  test::guarded("kept split", test::test_kept_split);
  test::guarded("surface and ruled", test::test_surface_and_ruled);
  test::guarded("curves", test::test_curves);
  test::guarded("refusal", test::test_refusal);
  if (test::failures == 0) {
    std::puts("test_loft_strips: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
