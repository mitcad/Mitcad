// SPDX-License-Identifier: MIT
// Sections along a cutting line of more than one leg (mitcad#3954): an
// offset section through four staggered holes of a plate shows all four in
// one cut, its jogs drawing no line across it; an angled section through
// two holes of different sizes shows the inclined leg's hole in its true
// place and size, turned into the first leg's plane, the bend drawing no
// line across the cut. A cross-section along such a line (mitcad#4013) shows
// the same cut faces, the bend drawing no line across them. An angled section
// of three bends shows every leg's hole at its true place and size and
// nothing twice, and limited to its line cuts only along it; a Section Depth
// hides what lies farther behind a straight, a limited, an offset and an
// angled cut, the cut faces staying the same (mitcad#6983).

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <limits>
#include <memory>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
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
  path.axis = gp_Dir(0.0, 0.0, 1.0);
  const double open = std::numeric_limits<double>::infinity();
  // The second leg's normal on the same side of the line as the first's.
  path.aligned = {{gp_Pnt(-60.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0), -open, 60.0},
                  {gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 1.0, 0.0), gp_Dir(-1.0, 1.0, 0.0), 0.0, open}};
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

  // A cross-section along the same line (mitcad#4013): the same cut faces,
  // the bend drawing no line across them either.
  spec.cross_section = true;
  const DrawnView cross = project_view({shape}, spec);
  CHECK_NEAR_TOL(cut_area(cross), cut_area(cut), 1e-6);
  CHECK(has_line(cross, 26.0, -10.0, 0.0) && has_line(cross, 34.0, -10.0, 0.0));
  CHECK(!has_line(cross, 0.0, -10.0, 0.0));

  // The plate marked to stay uncut (mitcad#4032): its cut faces by their
  // outlines alone, the bend drawing no line across them either.
  spec.uncut = {0};
  const DrawnView whole = project_view({shape}, spec);
  CHECK(whole.cuts.empty());
  CHECK(has_line(whole, 26.0, -10.0, 0.0) && has_line(whole, 34.0, -10.0, 0.0));
  CHECK(!has_line(whole, 0.0, -10.0, 0.0));
}

// Whether any visible line of the view reaches above `y` (by more than a
// micrometre).
bool reaches_above(const DrawnView& drawn, double y) {
  for (const DrawnCurve& c : drawn.curves) {
    if (!c.visible) {
      continue;
    }
    if (c.type == DrawnCurve::Type::Arc) {
      if (c.center[1] + c.radius > y + 1e-6) {
        return true;
      }
      continue;
    }
    for (const Point2& p : c.points) {
      if (p[1] > y + 1e-6) {
        return true;
      }
    }
  }
  return false;
}

// An aligned path through points of the XY plane seen from above, what lies
// to the left of the line taken away with `left`, else to its right; its
// ends open or at the points.
DrawingSectionPath angled(const std::vector<Point2>& corners, bool left, bool open) {
  DrawingSectionPath path;
  path.kind = DrawingSectionPath::Kind::Aligned;
  path.axis = gp_Dir(0.0, 0.0, 1.0);
  const double side = left ? 1.0 : -1.0;
  for (std::size_t k = 0; k + 1 < corners.size(); ++k) {
    const double dx = corners[k + 1][0] - corners[k][0];
    const double dy = corners[k + 1][1] - corners[k][1];
    DrawingSectionPath::AlignedLeg leg;
    leg.start = gp_Pnt(corners[k][0], corners[k][1], 0.0);
    leg.along = gp_Dir(dx, dy, 0.0);
    leg.normal = gp_Dir(-dy * side, dx * side, 0.0);
    leg.from = open && k == 0 ? -std::numeric_limits<double>::infinity() : 0.0;
    leg.to = open && k + 2 == corners.size() ? std::numeric_limits<double>::infinity() : std::hypot(dx, dy);
    path.aligned.push_back(leg);
  }
  return path;
}

// Whether a point of the view lies on a cut face.
bool hatched(const DrawnView& drawn, double x, double y) {
  for (const CutFace& face : drawn.cuts) {
    bool inside = false;
    for (const std::vector<Point2>& loop : face) {
      for (std::size_t i = 0; i < loop.size(); ++i) {
        const Point2& a = loop[i];
        const Point2& b = loop[(i + 1) % loop.size()];
        if ((a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])) {
          inside = !inside;
        }
      }
    }
    if (inside) {
      return true;
    }
  }
  return false;
}

// A plate 200 x 200 x 10 about the origin with a hole in the middle of each
// leg of a line of three bends: from (-80, 0) to (-30, 0), up at 45 degrees
// to (0, 30), on to (30, 30) and down at 45 degrees to (60, 0); a post
// stands on it at (12, -58), behind the second leg and the fourth alike.
// Seen from +y: every leg's hole at its place along the line laid straight,
// at its own size, no bend's line across the cut, and the post once.
void test_angled_section_of_three_bends() {
  TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-100.0, -100.0, 0.0), 200.0, 200.0, 10.0).Shape();
  plate = BRepAlgoAPI_Cut(plate, hole(-60.0, 0.0, 3.0)).Shape();
  plate = BRepAlgoAPI_Cut(plate, hole(-15.0, 15.0, 4.0)).Shape();
  plate = BRepAlgoAPI_Cut(plate, hole(15.0, 30.0, 5.0)).Shape();
  plate = BRepAlgoAPI_Cut(plate, hole(45.0, 15.0, 2.5)).Shape();
  const ShapePtr shape = std::make_shared<Shape>(plate);
  const ShapePtr post =
      std::make_shared<Shape>(BRepPrimAPI_MakeBox(gp_Pnt(10.0, -60.0, 10.0), 4.0, 4.0, 20.0).Shape());
  DrawingViewSpec spec;
  spec.toward_eye = gp_Dir(0.0, 1.0, 0.0);
  spec.x_axis = gp_Dir(1.0, 0.0, 0.0);
  spec.section = DrawingSection{gp_Pnt(-80.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0)};
  const std::vector<Point2> corners = {{-80.0, 0.0}, {-30.0, 0.0}, {0.0, 30.0}, {30.0, 30.0}, {60.0, 0.0}};
  spec.section_path = angled(corners, true, true);
  const DrawnView cut = project_view({shape, post}, spec);

  // The legs laid on the first one's line: the bends at -30, 12.43 and
  // 42.43, and the holes in the middle of theirs.
  const double slant = 30.0 * std::sqrt(2.0);
  const double second = -30.0 + slant / 2.0;
  const double third = -30.0 + slant + 15.0;
  const double fourth = -30.0 + slant + 30.0 + slant / 2.0;
  const double holes = 2.0 * (3.0 + 4.0 + 5.0 + 2.5);
  // From the plate's side (x -100) to where the fourth leg leaves it, at
  // (100, -40).
  CHECK_NEAR_TOL(cut_area(cut), (70.0 + slant + 30.0 + 70.0 * std::sqrt(2.0) - holes) * 10.0, 1e-6);
  const std::vector<std::pair<double, double>> places = {{-60.0, 3.0}, {second, 4.0}, {third, 5.0}, {fourth, 2.5}};
  for (const auto& [x, radius] : places) {
    CHECK(has_line(cut, x - radius, -10.0, 0.0) && has_line(cut, x + radius, -10.0, 0.0));
    CHECK(!hatched(cut, x, -5.0));
  }
  for (const double bend : {-30.0, -30.0 + slant, slant}) {
    CHECK(!has_line(cut, bend, -10.0, 0.0));
  }
  // The post, above the plate in the view (its y is -z): by the second leg
  // alone, whose plane is nearer than the fourth's.
  double low = 1e9;
  double high = -1e9;
  for (const DrawnCurve& c : cut.curves) {
    if (c.visible && c.source == 1) {
      for (const Point2& p : c.points) {
        low = std::min(low, p[0]);
        high = std::max(high, p[0]);
      }
    }
  }
  const double post_at = -30.0 + (42.0 - 58.0) / std::sqrt(2.0);
  CHECK_NEAR_TOL(low, post_at - 2.0 * std::sqrt(2.0), 1e-6);
  CHECK_NEAR_TOL(high, post_at + 2.0 * std::sqrt(2.0), 1e-6);

  // Limited to its line, all of it inside the plate: only the stretch drawn
  // is cut, the plate on both sides of it whole and seen.
  spec.section_path = angled(corners, true, false);
  const DrawnView inside = project_view({shape}, spec);
  CHECK_NEAR_TOL(cut_area(inside), (50.0 + slant + 30.0 + slant - holes) * 10.0, 1e-6);
  CHECK(hatched(inside, -75.0, -5.0) && !hatched(inside, -85.0, -5.0));
  CHECK(hatched(inside, fourth + slant / 2.0 - 5.0, -5.0) && !hatched(inside, fourth + slant / 2.0 + 5.0, -5.0));
  CHECK(has_line(inside, -100.0, -10.0, 0.0));

  // Started inside it and ended beyond its edge.
  const std::vector<Point2> beyond = {{-80.0, 0.0}, {-30.0, 0.0}, {0.0, 30.0}, {30.0, 30.0}, {120.0, -60.0}};
  spec.section_path = angled(beyond, true, false);
  const DrawnView out = project_view({shape}, spec);
  CHECK_NEAR_TOL(cut_area(out), (50.0 + slant + 30.0 + 70.0 * std::sqrt(2.0) - holes) * 10.0, 1e-6);
  CHECK(!hatched(out, -85.0, -5.0) && has_line(out, -100.0, -10.0, 0.0));
}

// A plate 100 x 60 x 10 with a rib 30 high on it (x 20 to 40, y 45 to 50),
// cut along y = 15 and seen from -y: the rib stands 30 behind the cut. With
// every kind of cutting line it is seen without a depth and gone with one
// of 20, the cut faces the same; so is a block the section leaves whole
// that stands there.
void test_section_depth() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 100.0, 60.0, 10.0).Shape();
  const TopoDS_Shape rib = BRepPrimAPI_MakeBox(gp_Pnt(20.0, 45.0, 5.0), 20.0, 5.0, 35.0).Shape();
  const ShapePtr part = std::make_shared<Shape>(BRepAlgoAPI_Fuse(plate, rib).Shape());
  const ShapePtr bare = std::make_shared<Shape>(plate);
  const ShapePtr block = std::make_shared<Shape>(rib);

  DrawingViewSpec straight;
  straight.toward_eye = gp_Dir(0.0, -1.0, 0.0);
  straight.x_axis = gp_Dir(1.0, 0.0, 0.0);
  straight.section = DrawingSection{gp_Pnt(0.0, 15.0, 0.0), gp_Dir(0.0, -1.0, 0.0)};
  const gp_Dir along(1.0, 0.0, 0.0);
  DrawingViewSpec limited = straight; // Only Along the Line
  limited.section_bound = DrawingSectionBound{along, 10.0, 90.0};
  DrawingViewSpec half = straight; // from beyond an edge to the middle
  half.section_bound = DrawingSectionBound{along, -10.0, 50.0};
  DrawingViewSpec offset = straight;
  {
    const double open = std::numeric_limits<double>::infinity();
    DrawingSectionPath path;
    path.kind = DrawingSectionPath::Kind::Offset;
    path.along = along;
    path.legs = {{0.0, -open, 60.0}, {-10.0, 60.0, open}};
    offset.section_path = path;
  }
  DrawingViewSpec one_bend = straight;
  one_bend.section_path = angled({{0.0, 15.0}, {70.0, 15.0}, {90.0, 35.0}}, false, true);
  DrawingViewSpec three_bends = straight;
  three_bends.section_path =
      angled({{0.0, 15.0}, {60.0, 15.0}, {70.0, 25.0}, {80.0, 25.0}, {90.0, 15.0}}, false, true);

  for (DrawingViewSpec spec : {straight, limited, half, offset, one_bend, three_bends}) {
    const DrawnView whole = project_view({part}, spec);
    CHECK(reaches_above(whole, 10.0));
    spec.section_depth = 20.0;
    const DrawnView shallow = project_view({part}, spec);
    CHECK(!shallow.curves.empty() && !reaches_above(shallow, 10.0));
    CHECK(cut_area(shallow) > 0.0);
    CHECK_NEAR_TOL(cut_area(shallow), cut_area(whole), 1e-6);
    CHECK(shallow.cuts.size() == whole.cuts.size());
    // Deep enough again.
    spec.section_depth = 32.0;
    CHECK(reaches_above(project_view({part}, spec), 10.0));

    // A body left whole, clipped at the depth too.
    spec.uncut = {1};
    CHECK(reaches_above(project_view({bare, block}, spec), 10.0));
    spec.section_depth = 20.0;
    CHECK(!reaches_above(project_view({bare, block}, spec), 10.0));
  }

  // Outside the stretch a limited section cuts, the part stays whole
  // whatever its depth.
  DrawingViewSpec beside = straight;
  beside.section_bound = DrawingSectionBound{along, 50.0, 90.0};
  beside.section_depth = 20.0;
  CHECK(reaches_above(project_view({part}, beside), 10.0));

  // A cross-section draws nothing behind its plane whatever the depth.
  DrawingViewSpec cross = straight;
  cross.cross_section = true;
  cross.section_depth = 20.0;
  CHECK_NEAR_TOL(cut_area(project_view({part}, cross)), 1000.0, 1e-6);
}

} // namespace

MITCAD_BUNDLED_TEST(drawing_section_path) {
  test::guarded("an offset section through four staggered holes", test_offset_section);
  test::guarded("an angled section through holes of two sizes", test_angled_section);
  test::guarded("an angled section of three bends", test_angled_section_of_three_bends);
  test::guarded("a section's depth behind every kind of cut", test_section_depth);
  if (test::failures == 0) {
    std::puts("test_drawing_section_path: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
