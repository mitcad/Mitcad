// SPDX-License-Identifier: MIT
// Surface Sweep of curves with a sweep's options (mitcad#6975, GitHub
// mitcad/Mitcad#1956): a guide rail, a second rail, guide surfaces, a twist
// and a taper, of open chains (one spline, three lines) and closed ones (a
// circle, a rectangle) along a line. An open chain's points lie where the
// solid sweep's laws place them; a closed chain's walls are those of the same
// profile's sweep. One valid sheet each, the walls named after their curves.
// The taper's refusals: curves with no side to lean to, curves that fold up.
// Without options the sweep is as it was.
//
// A taper of open chains round corners of the path (mitcad#7216): one sheet,
// its points beyond each corner where the taper's law puts them, walls outside
// the corner as large as the solid sweep's of the chain closed by a line, a
// step in the plane halving the corner on its inside, curves inside the path;
// refused in the solid sweep's words where the path turns back, the taper
// closes the curves or a run is too short for its corners.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <functional>
#include <set>
#include <string>
#include <vector>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "check_core.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// How far (mm) a wall may lie from the point the law gives: a copy of the
// curves is there, which the loft runs through.
constexpr double kOnWall = 2.0e-3;

PathCurve line(const std::string& name, const gp_Pnt& a, const gp_Pnt& b) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

// A quadratic Bezier curve through (a + 2 m + b) / 4 in its middle.
PathCurve arch(const std::string& name, const gp_Pnt& a, const gp_Pnt& m, const gp_Pnt& b) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::BSpline;
  piece.curve.degree = 2;
  piece.curve.poles = {a, m, b};
  piece.curve.knots = {0.0, 0.0, 0.0, 1.0, 1.0, 1.0};
  return piece;
}

// The curves' plane: YZ through the origin, square to the paths along X.
Frame yz() {
  Frame frame;
  frame.origin = gp_Pnt(0, 0, 0);
  frame.x_axis = gp_Dir(0, 1, 0);
  frame.y_axis = gp_Dir(0, 0, 1);
  return frame;
}

// The report's section: an open spline from (0, -10, 0) through (0, 0, -8) to
// (0, 10, 0).
Path open_spline() { return {arch("c1", gp_Pnt(0, -10, 0), gp_Pnt(0, 0, -16), gp_Pnt(0, 10, 0))}; }

// An open channel of three lines, 20 wide and 8 deep.
Path channel() {
  return {line("c1", gp_Pnt(0, -10, 0), gp_Pnt(0, -10, -8)), line("c2", gp_Pnt(0, -10, -8), gp_Pnt(0, 10, -8)),
          line("c3", gp_Pnt(0, 10, -8), gp_Pnt(0, 10, 0))};
}

Path closed_circle() {
  PathCurve piece;
  piece.name = "c1";
  piece.curve.kind = ModelCurveKind::Conic;
  piece.curve.center = gp_Pnt(0, 0, 0);
  piece.curve.normal = gp_Dir(1, 0, 0);
  piece.curve.x_axis = gp_Dir(0, 1, 0);
  piece.curve.major = 10.0;
  piece.curve.minor = 10.0;
  piece.curve.closed = true;
  return {piece};
}

// 20 x 12 about the path.
Path closed_rectangle() {
  return {line("c1", gp_Pnt(0, -10, -6), gp_Pnt(0, 10, -6)), line("c2", gp_Pnt(0, 10, -6), gp_Pnt(0, 10, 6)),
          line("c3", gp_Pnt(0, 10, 6), gp_Pnt(0, -10, 6)), line("c4", gp_Pnt(0, -10, 6), gp_Pnt(0, -10, -6))};
}

// A sweep along the line from (from, 0, 0) to (to, 0, 0).
SweepSpec along_x(double from, double to) {
  SweepSpec spec;
  spec.feature = "F4";
  spec.frame = yz();
  spec.path = {line("p1", gp_Pnt(from, 0, 0), gp_Pnt(to, 0, 0))};
  return spec;
}

// The report's rail: from (0, 10, 0) through (50, 25, 0) to (100, 10, 0), or
// its mirror image across the path.
Path rail(double side) {
  return {arch("r1", gp_Pnt(0, 10 * side, 0), gp_Pnt(50, 40 * side, 0), gp_Pnt(100, 10 * side, 0))};
}

// The closed chains as regions, their curves named alike.
Region named_region(Region region) {
  region.name = "r";
  int curve = 0;
  for (Segment& segment : region.loops[0].segments) {
    segment.name = "c" + std::to_string(++curve);
  }
  return region;
}

int faces_of_name(const Shape& shape, const std::string& name) {
  int count = 0;
  for (int k = 0; k < shape.face_count(); ++k) {
    for (const std::string& own : shape.face_names(k)) {
      count += own == name ? 1 : 0;
    }
  }
  return count;
}

double area_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape.occt(), props);
  return props.Mass();
}

double gap(const Shape& shape, const gp_Pnt& point) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), shape.occt());
  return distance.IsDone() && distance.NbSolution() > 0 ? distance.Value() : 1.0e9;
}

int count_of(const Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The sweep, or null with its error printed and counted.
ShapePtr swept(const char* what, const SweepSpec& spec, const Path& chain) {
  std::printf("%s\n", what);
  try {
    return sweep_sheet(spec, {chain});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
    CHECK(false);
    return nullptr;
  }
}

// One valid sheet with `pieces` walls for each of the chain's curves, named
// after it, on which all the points lie.
void check_sheet(const char* what, const ShapePtr& sheet, const Path& chain, int pieces,
                 const std::vector<gp_Pnt>& points) {
  CHECK(sheet != nullptr);
  if (!sheet) {
    return;
  }
  const int before = failures;
  CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
  CHECK(count_of(*sheet, TopAbs_SOLID) == 0);
  CHECK(count_of(*sheet, TopAbs_SHELL) == 1);
  CHECK(sheet->face_count() == pieces * static_cast<int>(chain.size()));
  for (const PathCurve& curve : chain) {
    const std::string name = "F4:side(" + curve.name + ")";
    if (pieces == 1) {
      CHECK(faces_of_name(*sheet, name) == 1);
    } else {
      for (int k = 0; k < pieces; ++k) {
        CHECK(faces_of_name(*sheet, name + "#" + std::to_string(k)) == 1);
      }
    }
  }
  for (const gp_Pnt& p : points) {
    const double d = gap(*sheet, p);
    if (!(d <= kOnWall)) {
      std::fprintf(stderr, "%s: (%g, %g, %g) lies %g off the walls\n", what, p.X(), p.Y(), p.Z(), d);
    }
    CHECK(d <= kOnWall);
  }
  if (failures != before) {
    std::fprintf(stderr, "%s: %d faces, area %g\n", what, sheet->face_count(), area_of(*sheet));
    for (int k = 0; k < sheet->face_count(); ++k) {
      for (const std::string& name : sheet->face_names(k)) {
        std::fprintf(stderr, "  face %d: %s\n", k, name.c_str());
      }
    }
  }
}

// A closed chain's walls and the same profile's: as many, as large.
void check_as_profile(const char* what, SweepSpec spec, const Path& chain, const Region& region) {
  const ShapePtr sheet = swept(what, spec, chain);
  check_sheet(what, sheet, chain, 1, {});
  spec.regions = {region};
  const ShapePtr walls = open_faces(*sweep(spec), spec.feature, {"start", "end"});
  if (sheet) {
    CHECK(sheet->face_count() == walls->face_count());
    CHECK_NEAR_TOL(area_of(*sheet), area_of(*walls), 1.0e-6);
  }
}

// Each option on both closed chains.
void check_closed(const char* what, const std::function<void(SweepSpec&)>& option) {
  SweepSpec spec = along_x(0, 100);
  option(spec);
  check_as_profile((std::string(what) + ", closed circle").c_str(), spec, closed_circle(),
                   named_region(circle_region(0, 0, 10)));
  check_as_profile((std::string(what) + ", closed rectangle").c_str(), spec, closed_rectangle(),
                   named_region(rectangle_region(-10, -6, 20, 12)));
}

void test_guide_rail() {
  SweepSpec spec = along_x(0, 100);
  spec.rail = rail(1);
  // The report's sweep: the width follows the rail, 10 to 25 to 10 each side.
  check_sheet("rail, open spline", swept("rail, open spline", spec, open_spline()), open_spline(), 1,
              {gp_Pnt(0, 10, 0), gp_Pnt(0, 0, -8), gp_Pnt(50, 25, 0), gp_Pnt(50, -25, 0), gp_Pnt(50, 0, -20),
               gp_Pnt(100, 10, 0), gp_Pnt(100, 0, -8)});
  check_sheet("rail, open lines", swept("rail, open lines", spec, channel()), channel(), 1,
              {gp_Pnt(50, 25, 0), gp_Pnt(50, 25, -20), gp_Pnt(50, -25, -20), gp_Pnt(100, 10, -8)});
  // Only towards the rail, and not at all; the plane rule meets the rail's
  // middle at the same place.
  spec.scaling = ProfileScaling::Stretch;
  check_sheet("rail, stretched", swept("rail, stretched", spec, open_spline()), open_spline(), 1,
              {gp_Pnt(50, 25, 0), gp_Pnt(50, -25, 0), gp_Pnt(50, 0, -8)});
  spec.scaling = ProfileScaling::None;
  check_sheet("rail, not sized", swept("rail, not sized", spec, open_spline()), open_spline(), 1,
              {gp_Pnt(50, 10, 0), gp_Pnt(50, 0, -8)});
  spec.scaling = ProfileScaling::Scale;
  spec.rail_point = RailPoint::Plane;
  check_sheet("rail, by the plane rule", swept("rail, by the plane rule", spec, open_spline()), open_spline(), 1,
              {gp_Pnt(50, 25, 0), gp_Pnt(50, 0, -20)});
  check_closed("rail", [](SweepSpec& s) { s.rail = rail(1); });
}

void test_second_rail() {
  SweepSpec spec = along_x(0, 100);
  spec.rail = rail(1);
  spec.rail2 = rail(-1);
  check_sheet("two rails, open spline", swept("two rails, open spline", spec, open_spline()), open_spline(), 1,
              {gp_Pnt(50, 25, 0), gp_Pnt(50, -25, 0), gp_Pnt(50, 0, -20), gp_Pnt(100, -10, 0)});
  check_closed("two rails", [](SweepSpec& s) {
    s.rail = rail(1);
    s.rail2 = rail(-1);
  });
}

void test_twist() {
  // A quarter turn about +X: Y goes to Z and Z to -Y.
  SweepSpec spec = along_x(0, 100);
  spec.twist = kPi / 2.0;
  const double half = 10.0 / std::sqrt(2.0);
  check_sheet("twist, open spline", swept("twist, open spline", spec, open_spline()), open_spline(), 1,
              {gp_Pnt(0, 10, 0), gp_Pnt(50, half, half), gp_Pnt(100, 0, 10), gp_Pnt(100, 0, -10), gp_Pnt(100, 8, 0)});
  check_sheet("twist, open lines", swept("twist, open lines", spec, channel()), channel(), 1,
              {gp_Pnt(100, 8, 10), gp_Pnt(100, 8, -10), gp_Pnt(100, 0, 10)});
  // Both ways from curves in the middle of the path.
  SweepSpec both = along_x(-50, 50);
  both.twist = kPi / 2.0;
  check_sheet("twist both ways", swept("twist both ways", both, open_spline()), open_spline(), 1,
              {gp_Pnt(0, 10, 0), gp_Pnt(50, half, half), gp_Pnt(-50, half, -half)});
  check_closed("twist", [](SweepSpec& s) { s.twist = kPi / 2.0; });
}

void test_taper() {
  SweepSpec spec = along_x(0, 100);
  spec.taper = kPi / 36.0;
  const double out = 100.0 * std::tan(spec.taper);
  // A spline moves out square to itself; the channel's sides and base lean
  // out by the angle, its ends level.
  check_sheet("taper, open spline", swept("taper, open spline", spec, open_spline()), open_spline(), 1,
              {gp_Pnt(0, 0, -8), gp_Pnt(50, 0, -8 - out / 2.0), gp_Pnt(100, 0, -8 - out)});
  check_sheet("taper, open lines", swept("taper, open lines", spec, channel()), channel(), 1,
              {gp_Pnt(100, 10 + out, 0), gp_Pnt(100, 10 + out, -8 - out), gp_Pnt(100, -10 - out, -8 - out)});
  SweepSpec narrowing = along_x(0, 100);
  narrowing.taper = -kPi / 90.0;
  const double in = 100.0 * std::tan(kPi / 90.0);
  check_sheet("narrowing taper", swept("narrowing taper", narrowing, channel()), channel(), 1,
              {gp_Pnt(100, 10 - in, 0), gp_Pnt(100, 10 - in, -8 + in), gp_Pnt(100, -10 + in, -8 + in)});
  // Out both ways from curves in the middle of the path: a crease there, two
  // walls per curve in one sheet.
  SweepSpec both = along_x(-50, 50);
  both.taper = spec.taper;
  check_sheet("taper both ways", swept("taper both ways", both, channel()), channel(), 2,
              {gp_Pnt(0, 10, -8), gp_Pnt(50, 10 + out / 2.0, -8 - out / 2.0),
               gp_Pnt(-50, -10 - out / 2.0, -8 - out / 2.0)});
  // A line beside the path leans away from it.
  const Path beside = {line("c1", gp_Pnt(0, -10, -5), gp_Pnt(0, 10, -5))};
  check_sheet("taper of a line", swept("taper of a line", spec, beside), beside, 1,
              {gp_Pnt(0, 10, -5), gp_Pnt(100, 10, -5 - out), gp_Pnt(100, -10, -5 - out)});
  check_closed("taper", [](SweepSpec& s) { s.taper = kPi / 36.0; });

  const Path through = {line("c1", gp_Pnt(0, -10, 0), gp_Pnt(0, 10, 0))};
  CHECK(throws_with([&] { sweep_sheet(spec, {through}); }, "has no side to lean the open curves to"));
  SweepSpec folding = spec;
  folding.taper = -kPi / 6.0;
  CHECK(throws_with([&] { sweep_sheet(folding, {channel()}); }, "closes the profile"));
}

// The path through the points.
Path through_points(const std::vector<gp_Pnt>& points) {
  Path path;
  for (std::size_t i = 0; i + 1 < points.size(); ++i) {
    path.push_back(line("p" + std::to_string(i + 1), points[i], points[i + 1]));
  }
  return path;
}

SweepSpec tapered_along(const Path& path, double taper) {
  SweepSpec spec = along_x(0, 100);
  spec.path = path;
  spec.taper = taper;
  return spec;
}

// One valid sheet of `faces` walls (0: any number), each named after one of
// the chain's curves, a curve's pieces numbered from 0 on, and all the points
// on it.
void check_cornered(const char* what, const SweepSpec& spec, const Path& chain, int faces,
                    const std::vector<gp_Pnt>& points) {
  const ShapePtr sheet = swept(what, spec, chain);
  if (!sheet) {
    return;
  }
  const int before = failures;
  CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
  CHECK(count_of(*sheet, TopAbs_SOLID) == 0);
  CHECK(count_of(*sheet, TopAbs_SHELL) == 1);
  CHECK(faces == 0 || sheet->face_count() == faces);
  std::set<std::string> names;
  for (int f = 0; f < sheet->face_count(); ++f) {
    CHECK(sheet->face_names(f).size() == 1);
    names.insert(sheet->face_names(f).begin(), sheet->face_names(f).end());
  }
  CHECK(static_cast<int>(names.size()) == sheet->face_count());
  std::size_t numbered = 0;
  for (const PathCurve& curve : chain) {
    std::size_t k = 0;
    while (names.count("F4:side(" + curve.name + ")#" + std::to_string(k)) == 1) {
      ++k;
    }
    CHECK(k >= 2);
    numbered += k;
  }
  CHECK(numbered == names.size());
  for (const gp_Pnt& p : points) {
    const double d = gap(*sheet, p);
    if (!(d <= kOnWall)) {
      std::fprintf(stderr, "%s: (%g, %g, %g) lies %g off the walls\n", what, p.X(), p.Y(), p.Z(), d);
    }
    CHECK(d <= kOnWall);
  }
  if (failures != before) {
    std::fprintf(stderr, "%s: %d faces, %d shells, area %g\n", what, sheet->face_count(),
                 count_of(*sheet, TopAbs_SHELL), area_of(*sheet));
    for (const std::string& name : names) {
      std::fprintf(stderr, "  %s\n", name.c_str());
    }
  }
}

// The area of the walls of one curve, in however many pieces.
double wall_area(const Shape& shape, const std::string& curve) {
  const std::string name = "F4:side(" + curve + ")";
  double area = 0.0;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& own : shape.face_names(f)) {
      if (own == name || own.compare(0, name.size() + 1, name + "#") == 0) {
        area += area_of(Shape(shape.face(f)));
      }
    }
  }
  return area;
}

// The channel closed by a line, as a profile.
Region closed_channel() {
  const std::vector<gp_Pnt2d> corners = {gp_Pnt2d(-10, 0), gp_Pnt2d(-10, -8), gp_Pnt2d(10, -8), gp_Pnt2d(10, 0)};
  Region region;
  region.loops.emplace_back();
  for (std::size_t i = 0; i < corners.size(); ++i) {
    Segment side;
    side.kind = SegmentKind::Line;
    side.start = corners[i];
    side.end = corners[(i + 1) % corners.size()];
    region.loops.front().segments.push_back(side);
  }
  return named_region(region);
}

void test_taper_round_corners() {
  const std::vector<gp_Pnt> up = {gp_Pnt(0, 0, 0), gp_Pnt(100, 0, 0), gp_Pnt(100, 0, 60)};
  std::vector<gp_Pnt> up_and_on = up;
  up_and_on.push_back(gp_Pnt(160, 0, 60));
  for (const double degrees : {5.0, -1.0}) {
    const double taper = degrees * kPi / 180.0;
    const double slope = std::tan(taper);
    const std::string way = degrees > 0.0 ? "widening" : "narrowing";
    // Up at x = 100: the channel's base (z = -8) and the spline's middle lie
    // outside the corner and come to x = 100 + 8 and the taper's offset, which
    // runs on from 100 mm: at z = s, 100 + s mm along the path. Each curve: a
    // wall each side of the corner, and the section run on to the plane
    // halving the corner each side of it.
    const auto base = [slope](double along) { return 8.0 + along * slope; };
    const auto half = [slope](double along) { return 10.0 + along * slope; };
    const SweepSpec one = tapered_along(through_points(up), taper);
    check_cornered(("one corner, " + way + ", channel").c_str(), one, channel(), 12,
                   {gp_Pnt(50, half(50), -base(50)), gp_Pnt(100, -half(100), -base(100)),
                    gp_Pnt(100 + base(100), half(100), -base(100)), gp_Pnt(100 + base(100), 0, 0),
                    gp_Pnt(100 + base(130), half(130), 30), gp_Pnt(100 + base(130), 0, 30),
                    gp_Pnt(100, -half(130), 30), gp_Pnt(100 + base(160), -half(160), 60),
                    gp_Pnt(100, half(160), 60)});
    check_cornered(("one corner, " + way + ", spline").c_str(), one, open_spline(), 0,
                   {gp_Pnt(50, 0, -base(50)), gp_Pnt(100 + base(100), 0, -base(100)),
                    gp_Pnt(100 + base(130), 0, 30), gp_Pnt(100 + base(160), 0, 60)});
    // Then along x again: the base comes inside that corner. Each curve has a
    // wall between the corners, one after the second, and a step in the plane
    // that halves it.
    const SweepSpec two = tapered_along(through_points(up_and_on), taper);
    check_cornered(("two corners, " + way + ", channel").c_str(), two, channel(), 18,
                   {gp_Pnt(100 + base(130), half(130), 30), gp_Pnt(100, -half(158), 58),
                    gp_Pnt(130, half(190), 60 - base(190)), gp_Pnt(130, -half(190), 60),
                    gp_Pnt(160, 0, 60 - base(220)), gp_Pnt(160, half(220), 60)});
    check_cornered(("two corners, " + way + ", spline").c_str(), two, open_spline(), 0,
                   {gp_Pnt(100 + base(130), 0, 30), gp_Pnt(130, 0, 60 - base(190)),
                    gp_Pnt(160, 0, 60 - base(220))});
    // The base is as large as the solid sweep's of the channel closed by a
    // line, which leans the sides on past the channel's ends.
    SweepSpec solid = one;
    solid.regions = {closed_channel()};
    const ShapePtr sheet = swept(("beside the solid sweep, " + way).c_str(), one, channel());
    if (sheet) {
      const double own = wall_area(*sheet, "c2");
      const double expected = wall_area(*sweep(solid), "c2");
      std::printf("the base %s: area %.6f, the solid sweep's %.6f\n", way.c_str(), own, expected);
      CHECK(expected > 1000.0);
      CHECK_NEAR_TOL(own, expected, 1.0e-6);
    }
    // To the side: c1 outside the corner (walls and sections run on), c3
    // inside it (walls and a step), the base c2 across it (all five).
    check_cornered(("a corner to the side, " + way).c_str(),
                   tapered_along(through_points({gp_Pnt(0, 0, 0), gp_Pnt(100, 0, 0), gp_Pnt(100, 60, 0)}), taper),
                   channel(), 12,
                   {gp_Pnt(100 + half(130), 30, -base(130)), gp_Pnt(100 - half(130), 30, -base(130)),
                    gp_Pnt(100 + half(100), -half(100), -base(100)), gp_Pnt(100, 60, -base(160)),
                    gp_Pnt(100 - half(160), 60, 0)});
    // Curves inside the path, a corner each way: forwards up as above;
    // backwards down at x = -50, the base inside that corner.
    check_cornered(("inside the path, " + way).c_str(),
                   tapered_along(through_points({gp_Pnt(-50, 0, -40), gp_Pnt(-50, 0, 0), gp_Pnt(100, 0, 0),
                                                 gp_Pnt(100, 0, 60)}),
                                 taper),
                   channel(), 21,
                   {gp_Pnt(0, 10, -8), gp_Pnt(100 + base(160), half(160), 60), gp_Pnt(100 + base(100), 0, -base(100)),
                    gp_Pnt(-25, -half(25), -base(25)), gp_Pnt(-50 + base(80), 0, -30),
                    gp_Pnt(-50 + base(90), half(90), -40), gp_Pnt(-50, -half(90), -40)});
  }

  // A corner into an arc about (140, 0, 0), up and over to x.
  const double taper = kPi / 36.0;
  PathCurve arc;
  arc.name = "p2";
  arc.curve.kind = ModelCurveKind::Conic;
  arc.curve.center = gp_Pnt(140, 0, 0);
  arc.curve.normal = gp_Dir(0, 1, 0);
  arc.curve.x_axis = gp_Dir(-1, 0, 0);
  arc.curve.major = 40.0;
  arc.curve.minor = 40.0;
  arc.curve.first = 0.0;
  arc.curve.last = kPi / 2.0;
  const double end = (100.0 + 20.0 * kPi) * std::tan(taper);
  check_cornered("a corner into an arc",
                 tapered_along({line("p1", gp_Pnt(0, 0, 0), gp_Pnt(100, 0, 0)), arc}, taper), channel(), 12,
                 {gp_Pnt(140, 0, 40 - 8 - end), gp_Pnt(140, 10 + end, 40 - 8 - end), gp_Pnt(140, -10 - end, 40)});

  // Refused as the solid sweep refuses it: a path back along itself, curves
  // that fold up past the corner, and a run too short for the walls inside
  // both its corners.
  const auto refused = [&](const std::vector<gp_Pnt>& points, double angle, const char* text) {
    const SweepSpec spec = tapered_along(through_points(points), angle);
    CHECK(throws_with([&] { sweep_sheet(spec, {channel()}); }, text));
  };
  refused({gp_Pnt(0, 0, 0), gp_Pnt(100, 0, 0), gp_Pnt(20, 0, 0.04)}, taper,
          "cannot be carried round a corner where the path turns back on itself");
  refused(up, -kPi / 45.0, "the Taper Angle closes the profile");
  refused({gp_Pnt(0, 0, 0), gp_Pnt(100, 0, 0), gp_Pnt(100, 0, -10), gp_Pnt(40, 0, -10)}, taper,
          "could not be carried round the corners of the path");
}

void test_end_scale() {
  SweepSpec spec = along_x(0, 100);
  spec.scale = 2.0;
  check_sheet("end scale", swept("end scale", spec, open_spline()), open_spline(), 1,
              {gp_Pnt(50, 15, 0), gp_Pnt(100, 20, 0), gp_Pnt(100, 0, -16)});
}

// A quarter of a helix on a cylinder of radius 20, the cylinder's wall the
// guide surface: a line out from the path stays square to the wall, from
// curves at the path's start and in its middle.
void test_guide_surface() {
  const double pitch = 40.0;
  const auto on_helix = [&](double radius, double angle) {
    return gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), pitch * angle / (2.0 * kPi));
  };
  const double first = kPi / 4.0;
  const double last = 3.0 * kPi / 4.0;
  PathCurve helix;
  helix.name = "p1";
  helix.curve.kind = ModelCurveKind::Helix;
  helix.curve.center = gp_Pnt(0, 0, 0);
  helix.curve.normal = gp_Dir(0, 0, 1);
  helix.curve.x_axis = gp_Dir(1, 0, 0);
  helix.curve.major = 20.0;
  helix.curve.minor = pitch;
  helix.curve.first = first;
  helix.curve.last = last;
  ExtrudeSpec wall;
  wall.feature = "F1";
  wall.regions = {named_region(circle_region(0, 0, 20))};
  wall.start = -5;
  wall.end = 30;
  const ShapePtr cylinder = extrude(wall);
  for (const double at : {first, (first + last) / 2.0}) {
    const char* what = at == first ? "guide surface, open line" : "guide surface both ways, open line";
    SweepSpec spec;
    spec.feature = "F4";
    spec.path = {helix};
    spec.guide = {{cylinder, "F1:side(c1)"}};
    const gp_Dir out(std::cos(at), std::sin(at), 0.0);
    const gp_Dir tangent(-20.0 * std::sin(at), 20.0 * std::cos(at), pitch / (2.0 * kPi));
    spec.frame.origin = on_helix(20.0, at);
    spec.frame.x_axis = out;
    spec.frame.y_axis = tangent.Crossed(out);
    const Path open = {line("c1", on_helix(20.0, at), on_helix(25.0, at))};
    check_sheet(what, swept(what, spec, open), open, at == first ? 1 : 2,
                {on_helix(25.0, first), on_helix(25.0, first + 0.4), on_helix(25.0, last), on_helix(22.0, last)});
    if (at != first) {
      continue;
    }
    // A closed circle beside the wall, as the same profile's.
    const gp_Pnt center = on_helix(24.0, at);
    PathCurve round;
    round.name = "c1";
    round.curve.kind = ModelCurveKind::Conic;
    round.curve.center = center;
    round.curve.normal = spec.frame.normal();
    round.curve.x_axis = out;
    round.curve.major = 2.0;
    round.curve.minor = 2.0;
    round.curve.closed = true;
    check_as_profile("guide surface, closed circle", spec, {round},
                     named_region(circle_region(4, 0, 2)));
  }
}

// Unchanged: without options the walls are the plain sweep's.
void test_without_options() {
  const SweepSpec spec = along_x(0, 100);
  const ShapePtr sheet = swept("no options", spec, channel());
  check_sheet("no options", sheet, channel(), 1, {gp_Pnt(100, 10, -8)});
  const ShapePtr plain = sweep_sheet("F4", {channel()}, spec.path, gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)), 1.0, 1.0,
                                     SweepOrientation::Perpendicular);
  if (sheet) {
    CHECK(sheet->face_count() == plain->face_count());
    CHECK_NEAR(area_of(*sheet), area_of(*plain));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(surface_sweep_options) {
  mitcad::geometry::enable_input_checks(true);
  test::guarded("guide rail", test::test_guide_rail);
  test::guarded("second rail", test::test_second_rail);
  test::guarded("twist", test::test_twist);
  test::guarded("taper", test::test_taper);
  test::guarded("taper round corners", test::test_taper_round_corners);
  test::guarded("end scale", test::test_end_scale);
  test::guarded("guide surface", test::test_guide_surface);
  test::guarded("without options", test::test_without_options);
  for (const std::string& change : mitcad::geometry::input_changes()) {
    std::fprintf(stderr, "an input changed: %s\n", change.c_str());
    ++test::failures;
  }
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("surface sweep options: all checks passed\n");
  return 0;
}
