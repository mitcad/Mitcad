// SPDX-License-Identifier: MIT
// A cancel stops the reported wedge's second fillet wherever it is
// (mitcad#3813, a follow-up of mitcad#3708).
//
// The reported design: a 60 degree wedge of radius 120 whose three corners
// are rounded with 10, extruded by 20. Its top face is rounded with 10,
// then the bottom face of that result: the step whose preview did not
// return on 0.82.0 (the kernel's walk failed there, and the ways round a
// failure ran on: the 0.1 % smaller retry, the narrow faces continued,
// the rings). Port patch 3708 builds it at once since; the same step with
// a radius larger than half the thickness still fails in the kernel and
// runs every way round a failure before it is refused, and one a little
// smaller than half the thickness leaves a strip of the side between the
// roundings.
//
// Each of these fillets runs first with a source that never says yes (its
// questions counted, the run stopped by the source once kRunLimit seconds
// have passed), then again with a source that says yes from its k-th
// question on, k spread over the questions of the first run. The fillet
// asks its source all the way: no stretch between two questions of the
// first run is longer than kReach, and once the source says yes the
// fillet returns within kReach (as Cancelled, or with the result or the
// refusal it had already come to after the last question), so a Cancel in
// the Fillet panel stops the step's work wherever it is, not only the
// application's wait for it (the kernel call given up, kernel/abandon.rs).
// The times are written for a plain build; they are multiplied by
// MITCAD_TEST_TIME_SCALE.
//
// The strips the bottom's rounding 0.1 % smaller leaves (9.99: a strip
// 0.01 high of each side face between the two roundings), as the 0.1 %
// smaller retry finds them where the kernel fails the rounding with 10
// (detail::strips_to_remove, given the rounding's contact as the retry
// gives it). The 9.99 rounding's corner pieces beside them are spindle
// tori whose hole is narrower than a strip (major radius 0.01, minor
// 9.99): OCCT's defeaturing grows them into the whole torus, passing
// through itself at its axis, and its intersections against them did not
// end (up to 14 s in one edge-face intersection and over 500 s in one
// face-face intersection without a cancel check). Since mitcad#3973 the
// strip removal does not hand it those strips: they stay
// (strips_to_remove counts them as left), and without_strips has nothing
// to remove and returns null at once, within kReach.

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <set>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeSegment.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Circle.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec.hxx>

#include "../src/dressup_strips.hpp"
#include "check.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "bundled_test.hpp"
#include "test_time_scale.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;
using Clock = std::chrono::steady_clock;

// The longest a cancel may wait: between two questions, and from the first
// yes to the fillet's return (seconds, times the time scale).
constexpr double kReach = 5.0;
// The first run of a fillet stops itself after this many seconds: the
// questions up to there are what the cancels are spread over.
constexpr double kRunLimit = 30.0;
// How far from its edges the rounding touches its faces, as the 0.1 %
// smaller retry gives it to the strips' removal: the rounding's own
// contact (largest_contact: the radius, the faces meeting at right
// angles). strips_to_remove takes the faces narrower than 2e-3 of it
// (0.02; the strips are 0.01 wide) that were at least twice that wide in
// the input (the side faces were 6.2 to 9.1 wide): the six strips, in one
// group, which stays beside the spindle tori (mitcad#3973).
constexpr double kStripContact = 10.0;
// A strip's width at that contact (strips_to_remove's `narrow`, twice 1 -
// kShrink of the contact, kShrink 0.999 in dressup.cpp): the corner
// pieces' holes (major radius 0.01) are narrower.
constexpr double kStripWidth = 2.0 * (1.0 - 0.999) * kStripContact;

double seconds_of(Clock::duration duration) { return std::chrono::duration<double>(duration).count(); }

// A source that says yes from its `yes_from`-th question on (never with 0),
// or once `limit` seconds have passed since it was made (never with 0). It
// counts its questions, remembers when it first said yes and the longest
// time between two of its questions (asked from OCCT's worker threads
// too).
class CancelAt final : public CancelSource {
public:
  CancelAt(long long yes_from, double limit)
      : m_yes_from(yes_from), m_limit(limit), m_start(Clock::now()), m_last(stamp(m_start)) {}

  bool cancel_requested() const noexcept override {
    const Clock::time_point now = Clock::now();
    const long long asked = ++m_asked;
    const long long last = m_last.exchange(stamp(now));
    const long long gap = stamp(now) - last;
    long long longest = m_longest.load();
    while (gap > longest && !m_longest.compare_exchange_weak(longest, gap)) {
    }
    if (m_said_yes.load()) {
      return true;
    }
    const bool yes = (m_yes_from > 0 && asked >= m_yes_from) ||
                     (m_limit > 0.0 && seconds_of(now - m_start) >= m_limit);
    if (yes) {
      bool no = false;
      if (m_said_yes.compare_exchange_strong(no, true)) {
        m_first_yes.store(stamp(now));
      }
    }
    return yes;
  }

  long long asked() const { return m_asked.load(); }
  bool said_yes() const { return m_said_yes.load(); }
  Clock::time_point first_yes() const { return Clock::time_point(Clock::duration(m_first_yes.load())); }
  // The longest time between two questions, from the source's making on.
  double longest_gap() const { return seconds_of(Clock::duration(m_longest.load())); }
  // The time from the last question to `end`.
  double since_last(Clock::time_point end) const {
    return seconds_of(end - Clock::time_point(Clock::duration(m_last.load())));
  }

private:
  static long long stamp(Clock::time_point at) { return at.time_since_epoch().count(); }

  long long m_yes_from;
  double m_limit;
  Clock::time_point m_start;
  mutable std::atomic<long long> m_asked{0};
  mutable std::atomic<long long> m_last;
  mutable std::atomic<long long> m_longest{0};
  mutable std::atomic<bool> m_said_yes{false};
  mutable std::atomic<long long> m_first_yes{0};
};

// The wedge of radius R, its sides at +-30 degrees from the apex at the
// origin, its corners rounded with c, from z = 0 to 2c (as
// test_fillet_wedge_full_round.cpp builds it), its faces named T:f0, ...
ShapePtr wedge(double R, double c) {
  const double t = std::sqrt((R - c) * (R - c) - c * c);
  const double c30 = std::cos(kPi / 6.0);
  const double cx = t * c30 + c * 0.5;
  const double cy = t * 0.5 - c * c30;
  const double phi = std::atan2(cy, cx);
  const double deg = kPi / 180.0;
  const double at = c * c30 / 0.5;
  const auto arc = [](double x, double y, double r, double from, double to) {
    const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(gp_Pnt(x, y, 0), gp::DZ(), gp::DX()), r);
    return BRepBuilderAPI_MakeEdge(circle, from, to).Edge();
  };
  const auto segment = [](const gp_Pnt& a, const gp_Pnt& b) {
    return BRepBuilderAPI_MakeEdge(GC_MakeSegment(a, b).Value()).Edge();
  };
  BRepBuilderAPI_MakeWire wire;
  wire.Add(segment(gp_Pnt(at * c30, -at * 0.5, 0), gp_Pnt(t * c30, -t * 0.5, 0)));
  wire.Add(arc(cx, -cy, c, -120.0 * deg, -phi));
  wire.Add(arc(0, 0, R, -phi, phi));
  wire.Add(arc(cx, cy, c, phi, 120.0 * deg));
  wire.Add(segment(gp_Pnt(t * c30, t * 0.5, 0), gp_Pnt(at * c30, at * 0.5, 0)));
  wire.Add(arc(2.0 * c, 0, c, 120.0 * deg, 240.0 * deg));
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape solid = BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 2.0 * c)).Shape();
  std::vector<Shape::NamedFace> named;
  int i = 0;
  for (TopExp_Explorer ex(solid, TopAbs_FACE); ex.More(); ex.Next()) {
    named.push_back({ex.Current(), {"T:f" + std::to_string(i++)}});
  }
  return std::make_shared<Shape>(solid, named);
}

// The name of the flat face at height z.
std::string flat_face_at(const Shape& body, double z) {
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() == GeomAbs_Plane && surface.Plane().Axis().Direction().IsParallel(gp::DZ(), 1e-9) &&
        std::abs(surface.Plane().Location().Z() - z) < 1e-7 && !body.face_names(f).empty()) {
      return body.face_names(f).front();
    }
  }
  return {};
}

// How a fillet ended.
enum class Outcome { Built, Refused, Cancelled };

const char* outcome_text(Outcome outcome) {
  switch (outcome) {
  case Outcome::Built:
    return "built";
  case Outcome::Refused:
    return "refused";
  case Outcome::Cancelled:
    return "cancelled";
  }
  return "?";
}

// One run of the fillet of `face` of `body` with `r`, stopped by `source`.
Outcome run(const Shape& body, const std::string& face, double r, const CancelSource& source, std::string& said) {
  FilletSet set;
  set.faces = {face};
  set.radius = r;
  try {
    const CancelScope scope(source);
    const ShapePtr made = fillet("F3", body, {set});
    return made ? Outcome::Built : Outcome::Refused;
  } catch (const Cancelled&) {
    return Outcome::Cancelled;
  } catch (const std::exception& error) {
    said = error.what();
    return Outcome::Refused;
  }
}

// The fillet of the wedge's bottom face with `r`, after its top face was
// rounded with 10: the first run, then cancels spread over its questions.
void check_cancels(const char* what, double r) {
  const ShapePtr body = wedge(120.0, 10.0);
  const std::string top = flat_face_at(*body, 20.0);
  CHECK(!top.empty());
  FilletSet set;
  set.faces = {top};
  set.radius = 10.0;
  ShapePtr first;
  try {
    first = fillet("F2", *body, {set});
  } catch (const std::exception& error) {
    std::printf("%s: the top face's rounding failed: %s\n", what, error.what());
  }
  CHECK(first != nullptr);
  if (!first) {
    return;
  }
  const std::string bottom = flat_face_at(*first, 0.0);
  CHECK(!bottom.empty());
  if (bottom.empty()) {
    return;
  }
  // The first run: its questions, the longest time between two of them.
  std::string said;
  const CancelAt counting(0, kRunLimit);
  const Outcome whole = run(*first, bottom, r, counting, said);
  const Clock::time_point ended = Clock::now();
  const long long questions = counting.asked();
  const double gap = std::max(counting.longest_gap(), counting.since_last(ended));
  std::printf("%s: %s after %lld questions (%s), the longest time between two %.3f s%s%s\n", what,
              outcome_text(whole), questions, counting.said_yes() ? "stopped at its limit" : "whole", gap,
              said.empty() ? "" : ": ", said.c_str());
  CHECK(mitcad::test_time::within(gap, kReach, std::string(what) + ": the longest time between two questions"));
  CHECK(questions > 0);
  if (counting.said_yes()) {
    // Stopped at the limit: as a cancel, within the reach.
    CHECK(whole == Outcome::Cancelled);
    CHECK(mitcad::test_time::within(seconds_of(ended - counting.first_yes()), kReach,
                                    std::string(what) + ": stopped at its limit"));
  }
  if (questions <= 0) {
    return;
  }
  // Cancels at the first question and spread over the rest.
  std::vector<long long> points{1};
  for (const double share : {0.25, 0.5, 0.75, 0.99}) {
    const long long k = std::llround(share * static_cast<double>(questions));
    points.push_back(std::max<long long>(1, k));
  }
  points.erase(std::unique(points.begin(), points.end()), points.end());
  for (const long long k : points) {
    std::string cancel_said;
    const CancelAt cancel(k, 0.0);
    const Outcome outcome = run(*first, bottom, r, cancel, cancel_said);
    const Clock::time_point back = Clock::now();
    const std::string at = std::string(what) + ": cancelled at question " + std::to_string(k);
    if (!cancel.said_yes()) {
      // (A run that asked fewer questions than the first: it ended before
      // its cancel.)
      std::printf("%s: %s before it (%lld questions)\n", at.c_str(), outcome_text(outcome), cancel.asked());
      continue;
    }
    const double took = seconds_of(back - cancel.first_yes());
    std::printf("%s: %s %.3f s after it%s%s\n", at.c_str(), outcome_text(outcome), took,
                cancel_said.empty() ? "" : ": ", cancel_said.c_str());
    CHECK(mitcad::test_time::within(took, kReach, at));
  }
}

// The reported step: built by port patch 3708 at once.
void test_reported_step() { check_cancels("the bottom rounded with 10", 10.0); }

// A rounding wider than half the thickness: the kernel fails, every way
// round a failure runs, then the refusal.
void test_wider_than_half() { check_cancels("the bottom rounded with 10.5", 10.5); }

// A rounding a little narrower than half the thickness: a strip of the
// side left between the roundings.
void test_narrower_than_half() { check_cancels("the bottom rounded with 9.99", 9.99); }

// Twice a face's area over the length of its boundary (as dressup.cpp
// measures a strip's width).
double width_of(const TopoDS_Face& face) {
  GProp_GProps area;
  BRepGProp::SurfaceProperties(face, area);
  double boundary = 0.0;
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    if (!BRep_Tool::Degenerated(TopoDS::Edge(ex.Current()))) {
      GProp_GProps length;
      BRepGProp::LinearProperties(ex.Current(), length);
      boundary += length.Mass();
    }
  }
  return boundary > 0.0 ? 2.0 * area.Mass() / boundary : 0.0;
}

// Each face of `smaller`: its surface type, its width and names, and for
// those narrower than 1 mm the input faces of its first name with their
// widths and the faces beside it (what strips_to_remove weighs).
void print_narrow_faces(const Shape& smaller, const Shape& input) {
  std::printf("the strips: %d faces, %d in the input\n", smaller.face_count(), input.face_count());
  const detail::Strips found = detail::strips_to_remove(smaller, input, kStripContact);
  for (int f = 0; f < smaller.face_count(); ++f) {
    const double width = width_of(smaller.face(f));
    const auto& names = smaller.face_names(f);
    const BRepAdaptor_Surface surface(smaller.face(f));
    std::printf("  face %d: type %d, width %.4f, made %d, names:", f, static_cast<int>(surface.GetType()), width,
                static_cast<int>(found.made[static_cast<std::size_t>(f)]));
    for (const auto& name : names) {
      std::printf(" %s", name.c_str());
    }
    if (width < 1.0 && !names.empty()) {
      std::printf("; in the input:");
      for (const int g : input.find_faces(names.front())) {
        std::printf(" %d (width %.4f)", g, width_of(input.face(g)));
      }
      std::printf("; beside:");
      for (const int g : found.beside[static_cast<std::size_t>(f)]) {
        std::printf(" %d%s", g, found.made[static_cast<std::size_t>(g)] != 0 ? "(made)" : "");
      }
    }
    std::printf("\n");
  }
}

// The strips of the bottom rounded with 9.99, as the 0.1 % smaller retry
// gives them to the strip removal: beside the rounding's corner pieces,
// spindle tori whose hole is narrower than a strip, they stay, and their
// removal (without_strips) returns at once with nothing removed, its
// source asked within kReach all the way (mitcad#3973).
void test_strips_removal_within_reach() {
  const ShapePtr body = wedge(120.0, 10.0);
  FilletSet set;
  set.faces = {flat_face_at(*body, 20.0)};
  set.radius = 10.0;
  ShapePtr first;
  ShapePtr smaller;
  try {
    first = fillet("F2", *body, {set});
    set.faces = {first ? flat_face_at(*first, 0.0) : std::string()};
    set.radius = 9.99;
    smaller = first ? fillet("F3", *first, {set}) : nullptr;
  } catch (const std::exception& error) {
    std::printf("the strips: the roundings failed: %s\n", error.what());
  }
  CHECK(first != nullptr);
  CHECK(smaller != nullptr);
  if (!first || !smaller) {
    return;
  }
  const detail::Strips found = detail::strips_to_remove(*smaller, *first, kStripContact);
  // The faces beside the strips on a torus through its own axis with a
  // hole narrower than a strip: the 9.99 rounding's three corner pieces
  // (major radius 10 - 9.99) at least.
  std::set<int> beside;
  for (const int f : found.left) {
    for (const int g : found.beside[static_cast<std::size_t>(f)]) {
      beside.insert(g);
    }
  }
  int spindles = 0;
  for (const int g : beside) {
    const BRepAdaptor_Surface surface(smaller->face(g), false);
    if (surface.GetType() == GeomAbs_Torus && surface.Torus().MajorRadius() < surface.Torus().MinorRadius() &&
        surface.Torus().MajorRadius() < kStripWidth) {
      ++spindles;
    }
  }
  std::printf("the strips: %zu to remove, %zu left, %d spindle tori beside them\n", found.faces.size(),
              found.left.size(), spindles);
  CHECK(found.faces.empty());
  CHECK(found.left.size() == 6);
  CHECK(spindles >= 3);
  if (found.faces.size() + found.left.size() != 6) {
    print_narrow_faces(*smaller, *first);
  }
  // Their removal: nothing to remove, back within kReach, never cancelled.
  const CancelAt counting(0, kRunLimit);
  const Clock::time_point start = Clock::now();
  Outcome outcome = Outcome::Refused;
  std::string said;
  try {
    const CancelScope scope(counting);
    outcome = detail::without_strips(*smaller, *first, kStripContact) ? Outcome::Built : Outcome::Refused;
  } catch (const Cancelled&) {
    outcome = Outcome::Cancelled;
  } catch (const std::exception& error) {
    said = error.what();
  }
  const Clock::time_point back = Clock::now();
  const double gap = std::max(counting.longest_gap(), counting.since_last(back));
  std::printf("the strips' removal: %s after %lld questions in %.3f s, the longest time between two %.3f s%s%s\n",
              outcome_text(outcome), counting.asked(), seconds_of(back - start), gap, said.empty() ? "" : ": ",
              said.c_str());
  CHECK(outcome == Outcome::Refused);
  CHECK(said.empty());
  CHECK(!counting.said_yes());
  CHECK(mitcad::test_time::within(seconds_of(back - start), kReach, "the strips' removal"));
  CHECK(mitcad::test_time::within(gap, kReach, "the strips' removal: the longest time between two questions"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_wedge_cancel) {
  test::guarded("test_reported_step", test::test_reported_step);
  test::guarded("test_wider_than_half", test::test_wider_than_half);
  test::guarded("test_narrower_than_half", test::test_narrower_than_half);
  test::guarded("test_strips_removal_within_reach", test::test_strips_removal_within_reach);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all tests passed\n");
  return 0;
}
