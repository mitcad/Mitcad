// SPDX-License-Identifier: MIT
// Port patch 7907: the check of a shape (BRepCheck_Analyzer), the check of
// its sub-shapes for crossing each other (BOPAlgo_ArgumentAnalyzer) and the
// distance of two curves stop at a user break of their progress range, on
// all their threads (mitcad#7907, a follow-up of mitcad#7139).
//
// BRepCheck_Analyzer had no progress range and ran to its end;
// BOPAlgo_ArgumentAnalyzer did not look at its own while it crossed one face
// with itself, nor while it prepared its pairs; the distance of two splines
// and the loop over the corners of an edge asked nothing.
//
// test_shape_check_stopped: plane faces of one wire each, a comb of slim
// teeth along the diagonal of the face's own axes, so that the box of every
// long edge meets those of all the others and the check intersects each pair.
// One of them, and eight, on one thread and on all: a break asked for
// kBreakAfter seconds after the check began is answered within kReach, the
// check not done and not valid.
// test_crossings_check_stopped: 4000 free-form faces apart from each other,
// their boxes prepared and each crossed with itself (0.03 s for one in the
// OCCT lab), and one comb turned along the world's diagonal, whose millions of
// pairs of boxes are chosen and sorted first, likewise.
// test_crossings_check_never_silent: the 4000 faces' check left to run for six
// seconds asks all the while. No edge meets a face there, and the step for
// such pairs asked a range without a progress indicator while it went through
// every edge: 1.1 s in the lab for half as many faces.
// test_boolean_with_steps_without_pairs: the intersection of two arguments that
// touch nowhere, a break asked for at a counted question: in the preparation, in
// the step for edges on faces, which expects no pairs, and never. Without a
// share of the progress that step asked nothing, and the break was not seen.
// test_distance_stopped: the distance of two curves with 1500 corners each,
// over two million pairs of pieces, asks the scope named for the thread.
// test_not_stopped: with a range that is never broken each check finds what
// it finds without one, on a valid body and on faults, on one thread and on
// all.
//
// The times are written for a plain build; they are multiplied by
// MITCAD_TEST_TIME_SCALE.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <mutex>
#include <string>
#include <type_traits>
#include <vector>

#include <BOPAlgo_Alerts.hxx>
#include <BOPAlgo_ArgumentAnalyzer.hxx>
#include <BOPAlgo_PaveFiller.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <Message_Report.hxx>
#include <Message_ThreadUserBreak.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"
#include "test_time_scale.hpp"

namespace {

using test::kPi;
using Clock = mitcad::test_time::WorkClock;

// The break is asked for this long after a check began (seconds).
constexpr double kBreakAfter = 0.5;
// The check returns within this of the break (seconds, times the time scale).
// The checks ask some milliseconds apart; the rest is for a machine busy with
// other tests. Every body takes several times the break to check to its end.
constexpr double kReach = 3.0;
// The longest a check left to run may go without a question (seconds, times
// the time scale).
constexpr double kSilence = 1.5;

double seconds_since(Clock::time_point start) {
  return std::chrono::duration<double>(Clock::now() - start).count();
}

// A progress indicator that asks for a break `after` seconds after it was
// made (never when `after` is negative), counts the questions and keeps the
// longest time without one; asked from the checks' worker threads too.
class BreakAfter final : public Message_ProgressIndicator {
public:
  explicit BreakAfter(double after) : m_start(Clock::now()), m_after(after) {}

  bool UserBreak() override {
    const std::lock_guard<std::mutex> lock(m_mutex);
    ++m_asked;
    const Clock::time_point now = Clock::now();
    m_silence = std::max(m_silence, (now - m_last).count());
    m_last = now;
    return m_after >= 0.0 && (now - m_start).count() >= m_after;
  }
  void Show(const Message_ProgressScope&, const bool) override {}

  // Read once the check has returned.
  long long asked() const { return m_asked; }
  double silence() const { return m_silence; }
  Clock::time_point start() const { return m_start; }

private:
  Clock::time_point m_start;
  double m_after;
  std::mutex m_mutex;
  long long m_asked = 0;
  Clock::time_point m_last = m_start;
  double m_silence = 0.0;
};

enum class Outcome { Stopped, Valid, Invalid };

const char* word(Outcome outcome) {
  return outcome == Outcome::Stopped ? "stopped" : outcome == Outcome::Valid ? "valid" : "invalid";
}

// The check of a shape in a progress range. (A template, so that this file
// compiles without the patch, whose range it is: then the check runs to its
// end.)
template <class Analyzer = BRepCheck_Analyzer>
Outcome check_shape(const TopoDS_Shape& shape, bool parallel, const Message_ProgressRange& range) {
  if constexpr (std::is_constructible_v<Analyzer, const TopoDS_Shape&, bool, bool, bool,
                                        const Message_ProgressRange&>) {
    const Analyzer check(shape, true, parallel, false, range);
    if (!check.IsDone()) {
      CHECK(!check.IsValid());
      CHECK(!check.IsValid(shape));
      return Outcome::Stopped;
    }
    return check.IsValid() ? Outcome::Valid : Outcome::Invalid;
  } else {
    static_cast<void>(range);
    const Analyzer check(shape, true, parallel);
    return check.IsValid() ? Outcome::Valid : Outcome::Invalid;
  }
}

// The check of the shape's sub-shapes crossing each other in a progress
// range; Invalid where some do.
Outcome check_crossings(const TopoDS_Shape& shape, bool parallel, const Message_ProgressRange& range) {
  BOPAlgo_ArgumentAnalyzer check;
  check.SetShape1(shape);
  check.ArgumentTypeMode() = false;
  check.SelfInterMode() = true;
  check.SmallEdgeMode() = false;
  check.SetRunParallel(parallel);
  check.Perform(range);
  if (check.GetReport()->HasAlert(STANDARD_TYPE(BOPAlgo_AlertUserBreak), Message_Fail)) {
    return Outcome::Stopped;
  }
  return check.GetCheckResult().IsEmpty() ? Outcome::Valid : Outcome::Invalid;
}

// A comb in the plane at height z: `teeth` teeth 200 long and 0.025 wide
// along one of the world's axes, the diagonal of the plane's.
TopoDS_Face comb(int teeth, double z) {
  constexpr double kPitch = 0.05;
  constexpr double kLong = 200.0;
  BRepBuilderAPI_MakePolygon outline;
  for (int k = 0; k < teeth; ++k) {
    const double x = k * kPitch;
    outline.Add(gp_Pnt(x, 0.0, z));
    outline.Add(gp_Pnt(x, kLong, z));
    outline.Add(gp_Pnt(x + 0.5 * kPitch, kLong, z));
    outline.Add(gp_Pnt(x + 0.5 * kPitch, 0.0, z));
  }
  outline.Add(gp_Pnt(teeth * kPitch, 0.0, z));
  outline.Add(gp_Pnt(teeth * kPitch, -1.0, z));
  outline.Add(gp_Pnt(0.0, -1.0, z));
  outline.Close();
  const gp_Pln plane(gp_Ax3(gp_Pnt(0.0, 0.0, z), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 1.0, 0.0)));
  return BRepBuilderAPI_MakeFace(plane, outline.Wire(), true).Face();
}

// The knots and multiplicities of a cubic B-spline of `poles` poles, simple
// inside.
struct Knots {
  explicit Knots(int poles) : at(1, poles - 2), times(1, poles - 2) {
    for (int k = 1; k <= poles - 2; ++k) {
      at(k) = k - 1;
      times(k) = k == 1 || k == poles - 2 ? 4 : 1;
    }
  }
  NCollection_Array1<double> at;
  NCollection_Array1<int> times;
};

// A cubic B-spline face over 0..100 in x and y with poles x poles poles in
// waves of 10.
TopoDS_Face waves(int poles) {
  NCollection_Array2<gp_Pnt> net(1, poles, 1, poles);
  for (int i = 0; i < poles; ++i) {
    for (int j = 0; j < poles; ++j) {
      const double x = 100.0 * i / (poles - 1.0);
      const double y = 100.0 * j / (poles - 1.0);
      net(i + 1, j + 1) = gp_Pnt(x, y, 2.0 * std::sin(0.2 * kPi * x) * std::sin(0.2 * kPi * y));
    }
  }
  const Knots knots(poles);
  const occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(net, knots.at, knots.at, knots.times, knots.times, 3, 3);
  return BRepBuilderAPI_MakeFace(surface, Precision::Confusion()).Face();
}

// A degree 1 B-spline edge through `poles` points that wind along x about
// (y, z = 0), a corner at each: the distance of two of them is searched for
// between each piece of the one and each of the other.
TopoDS_Edge winding(int poles, double y) {
  NCollection_Array1<gp_Pnt> at(1, poles);
  NCollection_Array1<double> knots(1, poles);
  NCollection_Array1<int> times(1, poles);
  for (int i = 0; i < poles; ++i) {
    at(i + 1) = gp_Pnt(0.5 * i, y + std::sin(0.9 * i), std::cos(0.7 * i));
    knots(i + 1) = i;
    times(i + 1) = i == 0 || i == poles - 1 ? 2 : 1;
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(at, knots, times, 1);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

TopoDS_Compound compound(const std::vector<TopoDS_Shape>& shapes) {
  BRep_Builder builder;
  TopoDS_Compound all;
  builder.MakeCompound(all);
  for (const TopoDS_Shape& shape : shapes) {
    builder.Add(all, shape);
  }
  return all;
}

// `check(range)` asked to stop kBreakAfter seconds after it began: stopped,
// within kReach of it.
template <class Check>
void check_stopped(const std::string& what, Check&& check) {
  const occ::handle<BreakAfter> breaker = new BreakAfter(kBreakAfter);
  const Outcome outcome = check(breaker->Start());
  const double took = seconds_since(breaker->start());
  std::printf("%s: %s after %.3f s, a break asked for at %.1f s, %lld questions\n", what.c_str(), word(outcome),
              took, kBreakAfter, breaker->asked());
  CHECK(outcome == Outcome::Stopped);
  CHECK(took >= kBreakAfter);
  CHECK(mitcad::test_time::within(took - kBreakAfter, kReach, what + " after the break"));
}

const char* threads(bool parallel) { return parallel ? ", on all threads" : ", on one thread"; }

void test_shape_check_stopped() {
  std::vector<TopoDS_Shape> combs;
  for (int k = 0; k < 8; ++k) {
    combs.push_back(comb(2500, 10.0 * k));
  }
  const TopoDS_Compound all = compound(combs);
  for (const bool parallel : {false, true}) {
    check_stopped(std::string("the check of a comb") + threads(parallel),
                  [&](const Message_ProgressRange& range) { return check_shape(combs.front(), parallel, range); });
    check_stopped(std::string("the check of eight combs") + threads(parallel),
                  [&](const Message_ProgressRange& range) { return check_shape(all, parallel, range); });
  }
}

// Wavy faces apart from each other.
TopoDS_Compound pile_of_waves(int count = 4000) {
  const TopoDS_Face face = waves(60);
  std::vector<TopoDS_Shape> faces;
  for (int k = 0; k < count; ++k) {
    gp_Trsf up;
    up.SetTranslation(gp_Vec(0.0, 0.0, 10.0 * k));
    faces.push_back(face.Moved(TopLoc_Location(up)));
  }
  return compound(faces);
}

void test_crossings_check_stopped() {
  const TopoDS_Compound all = pile_of_waves();
  // Turned, so that its teeth lie along the diagonal of the world's axes: the
  // box of every long edge then meets those of all the others, millions of
  // pairs. Unturned the teeth's boxes are apart, and the check is over at once.
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), -0.25 * kPi);
  const TopoDS_Shape teeth = comb(1500, 0.0).Moved(TopLoc_Location(turn));
  for (const bool parallel : {false, true}) {
    check_stopped(std::string("the crossings of 4000 wavy faces") + threads(parallel),
                  [&](const Message_ProgressRange& range) { return check_crossings(all, parallel, range); });
    check_stopped(std::string("the crossings of a comb") + threads(parallel),
                  [&](const Message_ProgressRange& range) { return check_crossings(teeth, parallel, range); });
  }
}

void test_crossings_check_never_silent() {
  const TopoDS_Compound all = pile_of_waves();
  const occ::handle<BreakAfter> breaker = new BreakAfter(6.0);
  const Outcome outcome = check_crossings(all, true, breaker->Start());
  std::printf("the crossings of 4000 wavy faces: %s after %.3f s, at most %.3f s without a question\n", word(outcome),
              seconds_since(breaker->start()), breaker->silence());
  CHECK(outcome != Outcome::Invalid);
  CHECK(mitcad::test_time::within(breaker->silence(), kSilence, "the longest time without a question"));
}

// A progress indicator that asks for a break from its question `from` on.
class BreakFromQuestion final : public Message_ProgressIndicator {
public:
  explicit BreakFromQuestion(long long from) : m_from(from) {}

  bool UserBreak() override {
    const std::lock_guard<std::mutex> lock(m_mutex);
    return ++m_asked >= m_from;
  }
  void Show(const Message_ProgressScope&, const bool) override {}

private:
  std::mutex m_mutex;
  long long m_from;
  long long m_asked = 0;
};

void test_boolean_with_steps_without_pairs() {
  // Two arguments of 200 wavy faces each, one's between the other's, none near
  // another: no step expects a pair.
  constexpr int kFaces = 200;
  const TopoDS_Compound one = pile_of_waves(kFaces);
  gp_Trsf between;
  between.SetTranslation(gp_Vec(0.0, 0.0, 5.0));
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(one);
  arguments.Append(one.Moved(TopLoc_Location(between)));
  // The preparation asks once for each of the 400 faces and 1600 edges. The
  // next to ask are the steps, once and once more for each edge.
  constexpr long long kPrepared = 5LL * 2 * kFaces;
  for (const bool parallel : {false, true}) {
    for (const long long from : {kPrepared / 2, kPrepared + 4LL * kFaces, 2 * kPrepared, 1000 * kPrepared}) {
      const occ::handle<BreakFromQuestion> breaker = new BreakFromQuestion(from);
      BOPAlgo_PaveFiller filler;
      filler.SetArguments(arguments);
      filler.SetRunParallel(parallel);
      filler.Perform(breaker->Start());
      const bool stopped = filler.GetReport()->HasAlert(STANDARD_TYPE(BOPAlgo_AlertUserBreak), Message_Fail);
      std::printf("a boolean without pairs%s, a break from question %lld on: %s\n", threads(parallel), from,
                  stopped ? "stopped" : "not stopped");
      CHECK(stopped == (from <= 2 * kPrepared));
      CHECK(filler.HasErrors() == stopped);
    }
  }
  // The least share beside the most pairs there can be, 2^31 in each step with
  // weights of 40 together, late in the progress: its range still asks. A
  // share of 0 does not.
  const occ::handle<BreakFromQuestion> now = new BreakFromQuestion(1);
  Message_ProgressScope steps(now->Start(), nullptr, 100);
  steps.Next(90);
  const Message_ProgressScope least(steps.Next(95.0 * 1.0e-3 / (40.0 * 2147483648.0)), nullptr, 1);
  const Message_ProgressScope none(steps.Next(0.0), nullptr, 1);
  CHECK(least.UserBreak());
  CHECK(!none.UserBreak());
}

void test_distance_stopped() {
  const TopoDS_Edge first = winding(1500, 0.0);
  const TopoDS_Edge second = winding(1500, 6.0);
  check_stopped("the distance of two curves with corners", [&](const Message_ProgressRange& range) {
    const Message_ProgressScope scope(range, nullptr, 1);
    const Message_ThreadUserBreak::Sentry sentry(scope);
    const BRepExtrema_DistShapeShape distance(first, second);
    return scope.UserBreak() ? Outcome::Stopped : Outcome::Valid;
  });
}

void test_not_stopped() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape();
  // Two edges of the outline cross.
  BRepBuilderAPI_MakePolygon bow;
  for (const gp_Pnt& p : {gp_Pnt(0, 0, 0), gp_Pnt(10, 10, 0), gp_Pnt(10, 0, 0), gp_Pnt(0, 7, 0)}) {
    bow.Add(p);
  }
  bow.Close();
  const TopoDS_Shape crossed = BRepBuilderAPI_MakeFace(gp_Pln(), bow.Wire(), true).Shape();
  // Two boxes, each through the other.
  const TopoDS_Shape boxes = compound({box, BRepPrimAPI_MakeBox(gp_Pnt(5.0, 5.0, 5.0), 10.0, 10.0, 10.0).Shape()});
  struct Case {
    const char* name;
    TopoDS_Shape shape;
    Outcome valid;
    Outcome crossings;
  };
  const std::vector<Case> cases = {{"a box", box, Outcome::Valid, Outcome::Valid},
                                   {"a comb of 20 teeth", comb(20, 0.0), Outcome::Valid, Outcome::Valid},
                                   {"a face whose outline crosses itself", crossed, Outcome::Invalid, Outcome::Invalid},
                                   {"two boxes through each other", boxes, Outcome::Valid, Outcome::Invalid}};
  for (const Case& c : cases) {
    for (const bool parallel : {false, true}) {
      const occ::handle<BreakAfter> never = new BreakAfter(-1.0);
      const Outcome valid = check_shape(c.shape, parallel, never->Start());
      const long long asked = never->asked();
      const occ::handle<BreakAfter> never_either = new BreakAfter(-1.0);
      const Outcome crossings = check_crossings(c.shape, parallel, never_either->Start());
      std::printf("%s%s: %s (%lld questions), crossings %s (%lld questions)\n", c.name, threads(parallel),
                  word(valid), asked, word(crossings), never_either->asked());
      CHECK(valid == c.valid);
      CHECK(crossings == c.crossings);
      CHECK(asked > 0);
      CHECK(never_either->asked() > 0);
      // Without a range.
      CHECK(check_shape(c.shape, parallel, Message_ProgressRange()) == c.valid);
      CHECK(check_crossings(c.shape, parallel, Message_ProgressRange()) == c.crossings);
    }
  }
}

MITCAD_PORT_TEST("7907", test_shape_check_stopped);
MITCAD_PORT_TEST("7907", test_crossings_check_stopped);
MITCAD_PORT_TEST("7907", test_crossings_check_never_silent);
MITCAD_PORT_TEST("7907", test_boolean_with_steps_without_pairs);
MITCAD_PORT_TEST("7907", test_distance_stopped);
MITCAD_PORT_TEST("7907", test_not_stopped);
} // namespace
