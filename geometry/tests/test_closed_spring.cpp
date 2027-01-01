// SPDX-License-Identifier: MIT
// A closed-wound spring (mitcad#8169): a coil of round wire as thick as its
// pitch, whose turns touch along a line, is one valid solid of the wire and the
// diameter asked; wire thicker than the pitch, and a square section or flat ends
// at the pitch, still overlap and are refused. A coil with a flat end cut back
// at both ends is that part of the whole one, in its place. Legs of its own wire
// join to both ends of the reported one of 46.5 turns, and whether a point lies in
// it is told without the kernel's classifier.
//
// The projection of such a spring for a drawing stops when it is cancelled,
// inside OCCT's hidden-line removal and after it, and draws the same with a
// source that never says yes. The view of the reported spring of 46.5 turns is
// drawn whole within its time, which is held against a control step.

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <limits>
#include <vector>

#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <IMeshTools_Parameters.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "../src/held_solids.hpp"
#include "check.hpp"
#include "mitcad/analysis/solid_lines.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/drawing.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "test_time_scale.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;
using Clock = mitcad::test_time::WorkClock;

constexpr double kTau = 6.283185307179586;
constexpr double kRadius = 12.75; // of the wire's middle about the axis

CoilSpec spring(double turns, double wire) {
  CoilSpec spec;
  spec.feature = "F1";
  spec.diameter = 2.0 * kRadius;
  spec.revolutions = turns;
  spec.pitch = 4.5;
  spec.section = CoilSection::Circular;
  spec.position = CoilPosition::OnCenter;
  spec.size = wire;
  return spec;
}

// The section stays in a plane through the axis (Pappus).
double wound(double angle, double wire) { return kTau / 8.0 * wire * wire * kRadius * angle; }

void test_closed_winding() {
  for (const double wire : {4.499, 4.5}) {
    const ShapePtr body = coil(spring(6.5, wire));
    CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
    CHECK_NEAR_TOL(volume(*body), wound(6.5 * kTau, wire), 0.05);
  }
  CHECK(throws_with([] { (void)coil(spring(6.5, 4.501)); }, "turns overlap"));
  CoilSpec square = spring(6.5, 4.5);
  square.section = CoilSection::Square;
  CHECK(throws_with([&] { (void)coil(square); }, "turns overlap"));
  CoilSpec flat = spring(6.5, 4.5);
  flat.start_flat = 1.0;
  CHECK(throws_with([&] { (void)coil(flat); }, "turns overlap"));
}

void test_a_flat_ended_coil_cut_back() {
  CoilSpec spec = spring(2.0, 3.0);
  spec.start_flat = kTau / 4.0;
  spec.start_transition = kTau / 4.0;
  const double all = 2.5 * kTau;
  const ShapePtr whole = coil(spec);
  CHECK_NEAR_TOL(volume(*whole), wound(all, 3.0), 0.5);
  spec.start_setback = kTau / 8.0;
  spec.end_setback = kTau / 2.0;
  const ShapePtr part = coil(spec);
  CHECK(BRepCheck_Analyzer(part->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*part), wound(all - 0.625 * kTau, 3.0), 0.5);
  // On the plane where it is cut, still flat; half a turn's rise short.
  const BoundingBox of_whole = bounding_box(*whole);
  const BoundingBox of_part = bounding_box(*part);
  CHECK_NEAR_TOL(of_part.min.Z(), of_whole.min.Z(), 1e-3);
  CHECK(of_part.max.Z() < of_whole.max.Z() - 2.0);
}

// A straight leg of the spring's own wire from its start down, or from its end
// up: the leg's cap is level, square to the coil's end, as the reported loops
// begin.
ShapePtr leg(double turns, bool at_end) {
  const gp_Pnt start(at_end ? -kRadius : kRadius, 0, at_end ? 4.5 * turns : 0.0);
  SweepSpec spec;
  spec.feature = at_end ? "F3" : "F2";
  spec.frame.origin = start;
  spec.frame.x_axis = gp_Dir(0, -1, 0);
  spec.frame.y_axis = gp_Dir(1, 0, 0);
  spec.regions = {circle(1, 0, 0, 2.25)};
  ModelCurve line;
  line.kind = ModelCurveKind::Line;
  line.start = start;
  line.end = gp_Pnt(start.X(), 0, start.Z() + (at_end ? 8.8 : -8.8));
  spec.path = {{"c1", line}};
  return sweep(spec);
}

// The coil of that many turns (and a half) with a leg joined to each end.
ShapePtr with_legs(double turns) {
  ShapePtr held = coil(spring(turns, 4.5));
  for (const bool at_end : {false, true}) {
    const BooleanResult made = boolean(BooleanOp::Join, {held.get()}, *leg(turns, at_end));
    CHECK(made.pieces.size() == 1);
    if (made.pieces.size() != 1) {
      return nullptr;
    }
    held = made.pieces.front().shape;
  }
  return held;
}

// The side of 46.5 turns is one face; the kernel looks for the lines on it at
// some 50 points and passed the leg by, the two then apart. The ends of a coil of
// 1.5 turns are the same, and take on as much of the legs in as many faces.
void test_legs_joined_to_many_turns() {
  const ShapePtr few = with_legs(1.5);
  const ShapePtr many = with_legs(46.5);
  CHECK(few && many);
  if (!few || !many) {
    return;
  }
  CHECK(BRepCheck_Analyzer(many->occt()).IsValid());
  std::printf("with its legs: %d faces of %.4f mm3 over 1.5 turns, %d of %.4f over 46.5\n", few->face_count(),
              volume(*few), many->face_count(), volume(*many));
  CHECK(many->face_count() == few->face_count());
  const double longer = volume(*coil(spring(46.5, 4.5))) - volume(*coil(spring(1.5, 4.5)));
  CHECK_NEAR_TOL(volume(*many) - volume(*few), longer, 0.01);
}

// Whether points lie in the spring is told by lines through them, also where its
// side is one face over 46.5 turns that touch: of the kernel's classifier, which
// goes through the whole of that face for each point, next to none is asked. The
// side is searched in stretches, of which few are held. A thin wire of one turn
// has a side as long for its width, which is searched as a whole: hundreds of
// such faces in a union of wrapped rings took gigabytes in stretches.
void test_points_told_in_many_turns() {
  const ShapePtr body = coil(spring(46.5, 4.5));
  detail::HeldSolids held(body->occt());
  mitcad::analysis::SolidLines lines(body->occt());
  const std::size_t before = detail::points_classified();
  std::size_t asked = 0;
  std::size_t told = 0;
  for (int half = 1; half < 93; half += 3, ++asked) {
    // The middle of the wire, on either side of the axis.
    const gp_Pnt middle(half % 2 == 0 ? kRadius : -kRadius, 0, 2.25 * half);
    CHECK(held.holds(middle));
    told += lines.told(middle, 1.0e-6) == mitcad::analysis::SolidLines::Told::Inside ? 1 : 0;
  }
  const std::size_t classified = detail::points_classified() - before;
  std::printf("%zu of %zu points in the wire told by lines, %zu asked of the classifier, %zu searches held\n", told,
              asked, classified, lines.held_searches());
  CHECK(classified <= asked / 5);
  CHECK(told >= asked - asked / 5);
  const std::size_t others = static_cast<std::size_t>(body->face_count()) - 1;
  CHECK(lines.held_searches() <= mitcad::analysis::SolidLines::kHeldSearches + others);
  for (const int half : {1, 46, 91}) {
    // A quarter of a millimetre off the wire, towards the axis.
    CHECK(!held.holds(gp_Pnt((half % 2 == 0 ? 1.0 : -1.0) * (kRadius - 2.5), 0, 2.25 * half)));
  }

  const ShapePtr thin = coil(spring(1.0, 0.5));
  mitcad::analysis::SolidLines round(thin->occt());
  for (int k = 0; k < 24; ++k) {
    const double angle = kTau * (k + 0.5) / 24.0;
    (void)round.told(gp_Pnt(kRadius * std::cos(angle), kRadius * std::sin(angle), 4.5 * angle / kTau), 1.0e-6);
  }
  CHECK(round.told(gp_Pnt(-kRadius, 0, 2.25), 1.0e-6) == mitcad::analysis::SolidLines::Told::Inside);
  std::printf("a thin turn of %d faces: %zu searches held\n", thin->face_count(), round.held_searches());
  CHECK(round.held_searches() <= static_cast<std::size_t>(thin->face_count()));
}

// Says yes from its n-th ask on.
class CountingSource final : public CancelSource {
public:
  explicit CountingSource(long yes_from) : m_yes_from(yes_from) {}
  bool cancel_requested() const noexcept override {
    if (++m_asked < m_yes_from) {
      return false;
    }
    if (!m_said_yes.exchange(true)) {
      m_first_yes = Clock::now();
    }
    return true;
  }
  void progressed() const noexcept override {}
  long asked() const { return m_asked.load(); }
  Clock::time_point first_yes() const { return m_first_yes; }

private:
  long m_yes_from;
  mutable std::atomic<long> m_asked{0};
  mutable std::atomic<bool> m_said_yes{false};
  mutable Clock::time_point m_first_yes;
};

// A view from the front, at full size on its sheet.
DrawingViewSpec front_view() {
  DrawingViewSpec spec;
  spec.toward_eye = gp_Dir(0, -1, 0);
  spec.x_axis = gp_Dir(1, 0, 0);
  spec.quick_deviation = 0.02;
  return spec;
}

// Exactly, and by triangles as the application asks for a spring's view.
void test_projection_cancelled() {
  const ShapePtr body = coil(spring(3.0, 4.0));
  for (const bool quick : {false, true}) {
    DrawingViewSpec spec = front_view();
    spec.hidden = true;
    spec.quick = quick;
    const std::size_t plain = project_view({body}, spec).curves.size();
    CHECK(plain > 0);
    const CountingSource never(std::numeric_limits<long>::max());
    {
      const CancelScope scope(never);
      CHECK(project_view({body}, spec).curves.size() == plain);
    }
    const long total = never.asked();
    std::printf("the %s view of a spring asks its source %ld times\n", quick ? "quick" : "exact", total);
    CHECK(total > 100);
    for (const long part : {4L, 2L}) {
      const CountingSource halfway(total / part);
      const CancelScope scope(halfway);
      CHECK(throws_with([&] { (void)project_view({body}, spec); }, "canceled"));
      const double after = std::chrono::duration<double>(Clock::now() - halfway.first_yes()).count();
      CHECK(mitcad::test_time::within(after, 1.0, "the view's stop after the first yes"));
    }
  }
}

// Says yes once the work has taken its time: on WorkClock, as a full machine
// keeps the projection waiting for a processor.
class DeadlineSource final : public CancelSource {
public:
  explicit DeadlineSource(double seconds) : m_seconds(seconds) {}
  bool cancel_requested() const noexcept override { return (Clock::now() - m_start).count() >= m_seconds; }
  void progressed() const noexcept override {}

private:
  double m_seconds;
  Clock::time_point m_start = Clock::now();
};

// How far the point lies from what a view draws seen (its arcs as 72 chords).
double from_seen(const DrawnView& view, const Point2& p) {
  double nearest = std::numeric_limits<double>::max();
  for (const DrawnCurve& curve : view.curves) {
    if (!curve.visible) {
      continue;
    }
    std::vector<Point2> points = curve.points;
    if (curve.type == DrawnCurve::Type::Arc) {
      points.clear();
      for (int k = 0; k <= 72; ++k) {
        const double at = curve.start + (curve.end - curve.start) * k / 72.0;
        points.push_back({curve.center[0] + curve.radius * std::cos(at), curve.center[1] + curve.radius * std::sin(at)});
      }
    }
    for (std::size_t k = 0; k + 1 < points.size(); ++k) {
      const double dx = points[k + 1][0] - points[k][0];
      const double dy = points[k + 1][1] - points[k][1];
      const double square = dx * dx + dy * dy;
      const double t =
          square > 0.0 ? std::clamp(((p[0] - points[k][0]) * dx + (p[1] - points[k][1]) * dy) / square, 0.0, 1.0) : 0.0;
      nearest = std::min(nearest, std::hypot(p[0] - points[k][0] - t * dx, p[1] - points[k][1] - t * dy));
    }
  }
  return nearest;
}

// How many times as long as the control step the view may take. On two loaded
// nodes it took 12.8 and 15.1 times as long (35 s on the wall clock both times,
// 2.3 to 2.7 s for the step; W-732). Before the repair of its contour it took
// some 78 times as long or more (over 90 s, and not done, for a step of about
// 1.2 s). The room of about 3 is for a load that comes and goes with the view
// alone: threefold was seen on a full node (W-655).
constexpr double kMostControls = 45.0;
// Where the view is stopped, in times of its limit by the control step before it
// alone: the step after it may show that the machine has become slower.
constexpr double kStopAt = 1.5;
constexpr double kControlTurns = 7.5;
constexpr int kControlRuns = 2; // on each side of the view

// The seconds of the control step, on average over kControlRuns: the mesh of a
// spring of few turns, as fine as the view's own, which is most of the view's
// work. Not a view of that spring: the fault of the contour made that one slow
// too (32 s for 3.5 turns), and the ratio would have hidden it.
double control_mesh_seconds(const TopoDS_Shape& body) {
  IMeshTools_Parameters parameters;
  parameters.Deflection = 0.02 / 1.5; // of front_view's quick_deviation
  parameters.Angle = 0.2;
  parameters.Relative = false;
  parameters.InParallel = true;
  const Clock::time_point start = Clock::now();
  for (int k = 0; k < kControlRuns; ++k) {
    const TopoDS_Shape copy = BRepBuilderAPI_Copy(body, true, false).Shape();
    const BRepMesh_IncrementalMesh mesher(copy, parameters);
    CHECK(mesher.IsDone());
  }
  return (Clock::now() - start).count() / kControlRuns;
}

// The reported spring's front view as a sheet at full size asks for it: drawn
// within its time (over 90 s before, and not done), each turn's side on the left
// and on the right. The projection's phases are printed, and its times whether
// it passes or not.
void test_long_spring_view() {
#ifndef _WIN32
  setenv("MITCAD_DRAWING_TRACE", "drawn", 1);
#endif
  const ShapePtr body = coil(spring(46.5, 4.5));
  const ShapePtr few_turns = coil(spring(kControlTurns, 4.5));
  DrawingViewSpec spec = front_view();
  spec.quick = true;
  const double control_before = control_mesh_seconds(few_turns->occt());
  DrawnView view;
  bool drawn = false;
  const Clock::time_point start = Clock::now();
  try {
    const DeadlineSource limit(kStopAt * kMostControls * control_before);
    const CancelScope scope(limit);
    view = project_view({body}, spec);
    drawn = true;
  } catch (const std::exception& error) {
    std::printf("the view was not drawn (it is stopped after %.1f s): %s\n", kStopAt * kMostControls * control_before,
                error.what());
  }
  const Clock::time_point end = Clock::now();
  const double seconds = (end - start).count();
  const double control_after = control_mesh_seconds(few_turns->occt());
  const double control = 0.5 * (control_before + control_after);
  std::printf("the view: %.1f s on the wall clock, %.1f s of processor time; the control step %.2f s before it and "
              "%.2f s after it; %.1f times as long (under %g wanted)\n",
              std::chrono::duration<double>(end.wall - start.wall).count(), end.processor - start.processor,
              control_before, control_after, seconds / control, kMostControls);
  // (Not times MITCAD_TEST_TIME_SCALE: a slower machine is slower for both.)
  CHECK(seconds < kMostControls * control);
  CHECK(drawn);
  if (!drawn) {
    return;
  }
  const double side = kRadius + 2.25;
  for (int k = 0; k < 46; ++k) {
    CHECK(from_seen(view, {-side, 4.5 * (k + 0.5)}) < 0.05);
    CHECK(k == 0 || from_seen(view, {side, 4.5 * k}) < 0.05);
  }
}

} // namespace

MITCAD_BUNDLED_TEST(closed_spring) {
  guarded("test_closed_winding", test_closed_winding);
  guarded("test_a_flat_ended_coil_cut_back", test_a_flat_ended_coil_cut_back);
  guarded("test_legs_joined_to_many_turns", test_legs_joined_to_many_turns);
  guarded("test_points_told_in_many_turns", test_points_told_in_many_turns);
  return failures == 0 ? 0 : 1;
}

MITCAD_BUNDLED_TEST(drawing_cancel) {
  guarded("test_projection_cancelled", test_projection_cancelled);
  return failures == 0 ? 0 : 1;
}

MITCAD_BUNDLED_TEST(spring_view) {
  guarded("test_long_spring_view", test_long_spring_view);
  return failures == 0 ? 0 : 1;
}

} // namespace test
