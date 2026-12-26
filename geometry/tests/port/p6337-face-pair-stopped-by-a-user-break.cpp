// SPDX-License-Identifier: MIT
// Port patch 6337: the intersection of one pair of faces in a boolean does
// not run away over faces that lie on each other, and answers a user break of
// the boolean's progress range while it runs (mitcad#6337, a follow-up of
// mitcad#6181).
//
// The cut of two walls of a reported design, up to 0.006 mm apart, stood for
// over 40 s in one pair of faces: the same B-spline surface twice, its inner
// knots written once more in the second, with a side that is one point but
// for the rounding of its poles. A walk from that point entered the stretch
// where the two are tangent with a step of 2e-7 and kept it across the whole
// face: 5 119 999 points, and no question for the cancel due at 4 s.
//
// test_walk_over_faces_on_each_other: three such pairs of 12 mm (plain
// numbers, no design's), walked from the point as the boolean does. Without
// the patch one of the six walks made 2 046 919 points and four had not ended
// after 30 s; in the OCCT lab they make 2502 to 5609 points with it. The
// walk's own loop stops at 250 000 (IntWalk_PWalking::Perform), which is the
// bound here.
//
// test_boolean_stopped_inside_one_pair_of_faces: two free-form faces of 100 x
// 100, the second 0.003 above and below the first in waves of 10, so that
// they lie within 0.003 of each other everywhere and cross along some twenty
// lines. The search for their section starts from thousands of points. A
// break asked for kBreakAfter seconds after the boolean began is answered
// within kReach, on one thread and on all: no result, and the faces as they
// were.
//
// test_section_the_same_in_a_range_without_a_break: the section of two
// coarser faces that cross along a few lines is the same in a range without a
// break as without a range.
//
// The times are written for a plain build; they are multiplied by
// MITCAD_TEST_TIME_SCALE.

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <string>

#include <BOPAlgo_Alerts.hxx>
#include <BOPAlgo_BOP.hxx>
#include <BOPAlgo_Operation.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_BSplineSurface.hxx>
#include <IntSurf_LineOn2S.hxx>
#include <IntSurf_PntOn2S.hxx>
#include <IntWalk_PWalking.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressRange.hxx>
#include <Message_ProgressScope.hxx>
#include <Message_Report.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Precision.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"
#include "test_time_scale.hpp"

namespace {

using test::kPi;
using Clock = std::chrono::steady_clock;

// The break is asked for this long after the boolean began (seconds): inside
// its only pair of faces.
constexpr double kBreakAfter = 0.5;
// The boolean returns within this of the break (seconds, times the time
// scale).
constexpr double kReach = 0.5;

double seconds_since(Clock::time_point start) {
  return std::chrono::duration<double>(Clock::now() - start).count();
}

// A progress indicator that asks for a break `after` seconds after it was
// made (never when `after` is negative) and counts the questions; asked from
// the boolean's worker threads too.
class BreakAfter final : public Message_ProgressIndicator {
public:
  explicit BreakAfter(double after) : m_start(Clock::now()), m_after(after) {}

  bool UserBreak() override {
    ++m_asked;
    return m_after >= 0.0 && seconds_since(m_start) >= m_after;
  }
  void Show(const Message_ProgressScope&, const bool) override {}

  long long asked() const { return m_asked.load(); }
  Clock::time_point start() const { return m_start; }

private:
  Clock::time_point m_start;
  double m_after;
  std::atomic<long long> m_asked{0};
};

// A cubic B-spline face over 0..size in x and y with poles x poles poles at
// z = 2 sin(2 pi x / 50) sin(2 pi y / 50) + amplitude sin(2 pi x / wave + 0.3).
TopoDS_Face waves(double size, int poles, double amplitude, double wave) {
  NCollection_Array2<gp_Pnt> net(1, poles, 1, poles);
  for (int i = 0; i < poles; ++i) {
    for (int j = 0; j < poles; ++j) {
      const double x = size * i / (poles - 1.0);
      const double y = size * j / (poles - 1.0);
      net(i + 1, j + 1) = gp_Pnt(x, y,
                                 2.0 * std::sin(2.0 * kPi * x / 50.0) * std::sin(2.0 * kPi * y / 50.0) +
                                     amplitude * std::sin(2.0 * kPi * x / wave + 0.3));
    }
  }
  const int count = poles - 2;
  NCollection_Array1<double> knots(1, count);
  NCollection_Array1<int> mults(1, count);
  for (int k = 0; k < count; ++k) {
    knots(k + 1) = k;
    mults(k + 1) = (k == 0 || k == count - 1) ? 4 : 1;
  }
  const occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(net, knots, knots, mults, mults, 3, 3);
  return BRepBuilderAPI_MakeFace(surface, Precision::Confusion()).Face();
}

void check_stopped(const TopoDS_Face& first, const TopoDS_Face& second, bool parallel) {
  const std::string what = parallel ? "on all threads" : "on one thread";
  const double tolerance = std::max(port::max_tolerance(first), port::max_tolerance(second));
  BOPAlgo_BOP common;
  common.AddArgument(first);
  common.AddTool(second);
  common.SetOperation(BOPAlgo_COMMON);
  common.SetNonDestructive(true);
  common.SetRunParallel(parallel);
  const occ::handle<BreakAfter> breaker = new BreakAfter(kBreakAfter);
  common.Perform(breaker->Start());
  const double took = seconds_since(breaker->start());
  const bool stopped =
      common.HasErrors() && common.GetReport()->HasAlert(STANDARD_TYPE(BOPAlgo_AlertUserBreak), Message_Fail);
  std::printf("%s: %s after %.3f s, a break asked for at %.1f s, %lld questions\n", what.c_str(),
              stopped ? "stopped" : (common.HasErrors() ? "failed" : "built"), took, kBreakAfter, breaker->asked());
  CHECK(stopped);
  CHECK(took >= kBreakAfter);
  CHECK(mitcad::test_time::within(took - kBreakAfter, kReach, "the boolean " + what + " after the break"));
  CHECK(port::valid(first));
  CHECK(port::valid(second));
  CHECK(std::max(port::max_tolerance(first), port::max_tolerance(second)) == tolerance);
}

void test_boolean_stopped_inside_one_pair_of_faces() {
  const TopoDS_Face first = waves(100.0, 60, 0.0, 10.0);
  const TopoDS_Face second = waves(100.0, 60, 0.003, 10.0);
  check_stopped(first, second, false);
  check_stopped(first, second, true);
}

// The edges and the length of the section of two faces.
struct Section {
  bool done = false;
  int edges = 0;
  double length = 0.0;
};

Section section_of(const TopoDS_Face& first, const TopoDS_Face& second, const Message_ProgressRange& range) {
  BRepAlgoAPI_Section section(first, second, false);
  section.SetNonDestructive(true);
  section.SetRunParallel(true);
  section.Build(range);
  Section out;
  out.done = section.IsDone() && !section.HasErrors();
  if (out.done) {
    out.edges = port::count_of(section.Shape(), TopAbs_EDGE);
    GProp_GProps props;
    BRepGProp::LinearProperties(section.Shape(), props);
    out.length = props.Mass();
  }
  return out;
}

void test_section_the_same_in_a_range_without_a_break() {
  const TopoDS_Face first = waves(50.0, 16, 0.0, 25.0);
  const TopoDS_Face second = waves(50.0, 16, 0.5, 25.0);
  const Section plain = section_of(first, second, Message_ProgressRange());
  const occ::handle<BreakAfter> never = new BreakAfter(-1.0);
  const Section ranged = section_of(first, second, never->Start());
  std::printf("the section: %d edges, %.9f long; in a range %d edges, %.9f long, %lld questions\n", plain.edges,
              plain.length, ranged.edges, ranged.length, never->asked());
  CHECK(plain.done);
  CHECK(ranged.done);
  CHECK(plain.edges >= 3);
  CHECK(ranged.edges == plain.edges);
  CHECK(std::abs(ranged.length - plain.length) < 1.0e-9);
}

// A cubic patch 12 mm long of two pieces along u and five along v, smooth
// across them (inner knots double), whose side u = 1 is one point but for the
// rounding of its poles; how far it turns and rises follows from `k`.
occ::handle<Geom_BSplineSurface> cap(int k) {
  const double turn = 1.0 + 0.25 * (k % 5);
  const double rise = 2.0 + 2.0 * (k / 5);
  NCollection_Array2<gp_Pnt> poles(1, 6, 1, 12);
  for (int j = 0; j < 12; ++j) {
    const double w = turn * j / 11.0;
    for (int i = 0; i < 6; ++i) {
      const double d = 12.0 * (5 - i) / 5.0;
      const double e = i == 5 ? 1.5e-13 : 0.0;
      poles(i + 1, j + 1) = gp_Pnt(531.0 + d * (1.0 - 0.4 * w * w) + e * (j % 3 - 1),
                                   -306.0 + d * w * (1.0 - 0.1 * w * w) + e * ((j + 1) % 3 - 1),
                                   11.0 + rise * d / 12.0 * (1.0 + 0.3 * w) + 0.1 * e * ((j / 2) % 3 - 1));
    }
  }
  const double u[] = {0.0, 0.5, 1.0};
  const double v[] = {0.0, 0.25, 0.45, 0.6, 0.8, 1.0};
  NCollection_Array1<double> u_knots(1, 3);
  NCollection_Array1<int> u_mults(1, 3);
  for (int i = 1; i <= 3; ++i) {
    u_knots(i) = u[i - 1];
    u_mults(i) = i == 2 ? 2 : 4;
  }
  NCollection_Array1<double> v_knots(1, 6);
  NCollection_Array1<int> v_mults(1, 6);
  for (int i = 1; i <= 6; ++i) {
    v_knots(i) = v[i - 1];
    v_mults(i) = i == 1 || i == 6 ? 4 : 2;
  }
  return new Geom_BSplineSurface(poles, u_knots, v_knots, u_mults, v_mults, 3, 3);
}

void test_walk_over_faces_on_each_other() {
  constexpr int kMostPoints = 250000;
  // The tolerance, deflection and step the boolean walks the reported pair
  // with (faces of 1e-7 and 1e-4 mm).
  constexpr double kTolerance = 1.002e-4;
  constexpr double kDeflection = 0.01;
  constexpr double kIncrement = 0.001;
  // (The quickest without the patch first; one that runs away ends the test.)
  for (const int k : {12, 9, 14}) {
    const occ::handle<Geom_BSplineSurface> first = cap(k);
    const occ::handle<Geom_BSplineSurface> second = cap(k);
    second->InsertUKnot(0.5, 3, Precision::PConfusion(), false);
    for (const double v : {0.25, 0.45, 0.6, 0.8}) {
      second->InsertVKnot(v, 3, Precision::PConfusion(), false);
    }
    CHECK(second->UMultiplicity(2) == 3 && second->VMultiplicity(2) == 3);
    const occ::handle<GeomAdaptor_Surface> on_first = new GeomAdaptor_Surface(first);
    const occ::handle<GeomAdaptor_Surface> on_second = new GeomAdaptor_Surface(second);
    for (const int node : {1, 15}) {
      NCollection_Array1<double> start(1, 4);
      start(1) = start(3) = 1.0;
      start(2) = start(4) = node / 21.0;
      IntWalk_PWalking walk(on_first, on_second, kTolerance, kTolerance, kDeflection, kIncrement);
      const Clock::time_point begun = Clock::now();
      walk.Perform(start, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0);
      const int points = walk.IsDone() ? walk.NbPoints() : 0;
      std::printf("cap %d from v = %d/21: %d points in %.3f s\n", k, node, points, seconds_since(begun));
      CHECK(points <= kMostPoints);
      if (points > kMostPoints) {
        return;
      }
      // Every point lies on both surfaces within the tolerance.
      double farthest = 0.0;
      for (int i = 1; i <= points; ++i) {
        double u1 = 0.0, v1 = 0.0, u2 = 0.0, v2 = 0.0;
        walk.Value(i).Parameters(u1, v1, u2, v2);
        farthest = std::max(farthest, first->Value(u1, v1).Distance(second->Value(u2, v2)));
      }
      CHECK(farthest <= kTolerance);
    }
  }
}

MITCAD_PORT_TEST("6337", test_walk_over_faces_on_each_other);
MITCAD_PORT_TEST("6337", test_boolean_stopped_inside_one_pair_of_faces);
MITCAD_PORT_TEST("6337", test_section_the_same_in_a_range_without_a_break);

} // namespace
