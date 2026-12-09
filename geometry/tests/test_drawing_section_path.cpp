// SPDX-License-Identifier: MIT
// Sections along a cutting line of more than one leg (mitcad#3954): an
// offset section through four staggered holes of a plate shows all four in
// one cut, its jogs drawing no line across it; an angled section through
// two holes of different sizes shows the inclined leg's hole in its true
// place and size, turned into the first leg's plane, the bend drawing no
// line across the cut.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <limits>
#include <memory>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/drawing.hpp"
#include "bundled_test.hpp"

namespace {

using namespace mitcad::geometry;

TopoDS_Shape hole(double x, double y, double radius) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, -1.0), gp_Dir(0.0, 0.0, 1.0)), radius, 12.0).Shape();
}

// A visible line from (x, y0) to (x, y1) in the view.
bool has_line(const DrawnView& drawn, double x, double y0, double y1) {
  const auto same = [](double a, double b) { return std::abs(a - b) <= 1e-6; };
  for (const DrawnCurve& c : drawn.curves) {
    if (!c.visible || c.type != DrawnCurve::Type::Line || c.points.size() < 2) {
      continue;
    }
    const Point2 a = c.points.front();
    const Point2 b = c.points.back();
    if (same(a[0], x) && same(b[0], x) && same(std::min(a[1], b[1]), y0) && same(std::max(a[1], b[1]), y1)) {
      return true;
    }
  }
  return false;
}

double cut_area(const DrawnView& drawn) {
  double total = 0.0;
  for (const CutFace& face : drawn.cuts) {
    double face_area = 0.0;
    for (const std::vector<Point2>& loop : face) {
      double a = 0.0;
      for (std::size_t i = 0; i < loop.size(); ++i) {
        const Point2& p = loop[i];
        const Point2& q = loop[(i + 1) % loop.size()];
        a += p[0] * q[1] - q[0] * p[1];
      }
      face_area += a / 2.0;
    }
    total += std::abs(face_area);
  }
  return total;
}

// A plate 100 x 40 x 10 from the origin with four holes of radius 3 through
// it, two on y = 10 (x 15 and 60) and two on y = 30 (x 40 and 85); cut by
// the line drawn on its top view along y = 10 to x 27.5, across to y = 30,
// along it to x 50, back to y = 10, along it to x 72.5, across to y = 30
// and along it on: seen from the front (-y), each hole cut through its
// axis.
void test_offset_section() {
  TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 100.0, 40.0, 10.0).Shape();
  for (const auto& [x, y] : {std::pair{15.0, 10.0}, std::pair{40.0, 30.0}, std::pair{60.0, 10.0},
                             std::pair{85.0, 30.0}}) {
    plate = BRepAlgoAPI_Cut(plate, hole(x, y, 3.0)).Shape();
  }
  const ShapePtr shape = std::make_shared<Shape>(plate);
  DrawingViewSpec spec;
  spec.toward_eye = gp_Dir(0.0, -1.0, 0.0);
  spec.x_axis = gp_Dir(1.0, 0.0, 0.0);
  // What lies in front of each leg (towards -y) goes.
  spec.section = DrawingSection{gp_Pnt(0.0, 10.0, 0.0), gp_Dir(0.0, -1.0, 0.0)};
  DrawingSectionPath path;
  path.kind = DrawingSectionPath::Kind::Offset;
  path.along = gp_Dir(1.0, 0.0, 0.0);
  const double open = std::numeric_limits<double>::infinity();
  // Depths along the normal from y = 10: the legs on y = 30 lie 20 behind.
  path.legs = {{0.0, -open, 27.5}, {-20.0, 27.5, 50.0}, {0.0, 50.0, 72.5}, {-20.0, 72.5, open}};
  spec.section_path = path;
  const DrawnView cut = project_view({shape}, spec);

  // Every leg's cut: the plate's 100 x 10 less the four holes.
  CHECK_NEAR_TOL(cut_area(cut), (100.0 - 4.0 * 6.0) * 10.0, 1e-6);
  CHECK(cut.cuts.size() == 8);
  // All four holes' walls seen in the one view.
  for (const double x : {12.0, 18.0, 37.0, 43.0, 57.0, 63.0, 82.0, 88.0}) {
    CHECK(has_line(cut, x, 0.0, 10.0));
  }
  CHECK(has_line(cut, 0.0, 0.0, 10.0) && has_line(cut, 100.0, 0.0, 10.0));
  // The jogs are transitions: no line across the cut.
  for (const double x : {27.5, 50.0, 72.5}) {
    CHECK(!has_line(cut, x, 0.0, 10.0));
  }

  // Limited to its line from x 5 to x 95: the plate's ends stay whole.
  path.legs.front().from = 5.0;
  path.legs.back().to = 95.0;
  spec.section_path = path;
  const DrawnView limited = project_view({shape}, spec);
  CHECK_NEAR_TOL(cut_area(limited), (90.0 - 4.0 * 6.0) * 10.0, 1e-6);
}

// A plate 100 x 100 x 10 about the origin with a hole of radius 3 at
// (-30, 0) and one of radius 4 at 30 from the origin at 45 degrees; cut by
// the line drawn on its top view from (-60, 0) to the origin and on at 45
// degrees: seen from +y, the inclined leg turned into the plane y = 0.
void test_angled_section() {
  TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-50.0, -50.0, 0.0), 100.0, 100.0, 10.0).Shape();
  const double d = 30.0 / std::sqrt(2.0);
  plate = BRepAlgoAPI_Cut(plate, hole(-30.0, 0.0, 3.0)).Shape();
  plate = BRepAlgoAPI_Cut(plate, hole(d, d, 4.0)).Shape();
  const ShapePtr shape = std::make_shared<Shape>(plate);
  DrawingViewSpec spec;
  spec.toward_eye = gp_Dir(0.0, 1.0, 0.0);
  spec.x_axis = gp_Dir(1.0, 0.0, 0.0);
  // The view's y is -z: the plate from y -10 to 0.
  spec.section = DrawingSection{gp_Pnt(-60.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0)};
  DrawingSectionPath path;
  path.kind = DrawingSectionPath::Kind::Aligned;
  path.bend = gp_Pnt(0.0, 0.0, 0.0);
  path.axis = gp_Dir(0.0, 0.0, 1.0);
  path.first = gp_Dir(1.0, 0.0, 0.0);
  path.second = gp_Dir(1.0, 1.0, 0.0);
  // On the same side of the line as the first leg's normal.
  path.normal = gp_Dir(-1.0, 1.0, 0.0);
  path.before = std::numeric_limits<double>::infinity();
  path.after = std::numeric_limits<double>::infinity();
  spec.section_path = path;
  const DrawnView cut = project_view({shape}, spec);

  // The first leg's cut from x -50 to the bend less its hole, the second's
  // in its true length (to the plate's corner, 50 * sqrt 2) less its hole.
  CHECK_NEAR_TOL(cut_area(cut), (50.0 - 6.0) * 10.0 + (50.0 * std::sqrt(2.0) - 8.0) * 10.0, 1e-6);
  CHECK(has_line(cut, -33.0, -10.0, 0.0) && has_line(cut, -27.0, -10.0, 0.0));
  // The inclined leg's hole where it lies along it, at its own size, not
  // foreshortened.
  CHECK(has_line(cut, 26.0, -10.0, 0.0) && has_line(cut, 34.0, -10.0, 0.0));
  CHECK(!has_line(cut, 26.0 / std::sqrt(2.0), -10.0, 0.0));
  // The bend is a transition: no line across the cut.
  CHECK(!has_line(cut, 0.0, -10.0, 0.0));
}

} // namespace

MITCAD_BUNDLED_TEST(drawing_section_path) {
  test::guarded("an offset section through four staggered holes", test_offset_section);
  test::guarded("an angled section through holes of two sizes", test_angled_section);
  if (test::failures == 0) {
    std::puts("test_drawing_section_path: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
