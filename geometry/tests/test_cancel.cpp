// SPDX-License-Identifier: MIT
// Long operations stopped on request (P7e): a modelled thread (OCCT's
// sweeps and boolean cut; seconds in a debug build) asks its source as it
// goes and reports its progress to it (mitcad#82), stops inside when the
// source says so or another thread cancels,
// and throws Cancelled, also while a thread builds its tools on all cores
// (mitcad#843); the scope restores the source before it, and a
// source that never says yes changes nothing. A kernel step built within
// a time (mitcad#3614) stops once the time is up, as on a request. A
// plane's section of a body (mitcad#4098) stops between its faces and
// inside each face's section, and a body's tight box (mitcad#7744) between
// the faces it measures.

#include <atomic>
#include <chrono>
#include <exception>
#include <limits>
#include <memory>
#include <string>
#include <thread>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>

#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/sketch_ref.hpp"
#include "mitcad/geometry/thread.hpp"
#include "test_time_scale.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;
using Clock = mitcad::test_time::WorkClock;

// A source that says yes from its n-th ask on; it remembers how often it
// was asked and when it first said yes.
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

  // The algorithms' progress (mitcad#82).
  void progressed() const noexcept override { ++m_progressed; }

  long asked() const { return m_asked.load(); }
  long progressed_count() const { return m_progressed.load(); }
  // (Read once the operation has ended.)
  Clock::time_point first_yes() const { return m_first_yes; }

private:
  long m_yes_from;
  mutable std::atomic<long> m_asked{0};
  mutable std::atomic<long> m_progressed{0};
  mutable std::atomic<bool> m_said_yes{false};
  mutable Clock::time_point m_first_yes;
};

// M10x1.5 cut into a 10 mm rod `length` long.
ShapePtr rod(double length) { return extrude("F2", {circle(1, 0, 0, 5)}, 0, length); }

ThreadSpec m10() {
  ThreadSpec spec;
  spec.feature = "F3";
  spec.faces = {"F2:side(c1)"};
  spec.pitch = 1.5;
  // The basic profile: D, D1 = D - 5H/4, D2 = D - 3H/4.
  spec.major = 10.0;
  spec.minor = 10.0 - 1.25 * 0.8660254037844386 * 1.5;
  spec.pitch_diameter = 10.0 - 0.75 * 0.8660254037844386 * 1.5;
  return spec;
}

double ms(Clock::duration duration) {
  return std::chrono::duration<double, std::milli>(duration).count();
}

// Whether what was to stop did so within a second, times the machine's
// time scale (docs/development.md, "A slower machine").
bool stops_in_time(double milliseconds, const char* what) {
  return mitcad::test_time::within(milliseconds / 1000.0, 1.0, what);
}

void test_scopes() {
  CHECK(!cancel_requested());
  throw_if_cancelled();
  CancelFlag outer;
  CancelFlag inner;
  outer.cancel();
  {
    const CancelScope a(outer);
    CHECK(cancel_requested());
    {
      const CancelScope b(inner);
      CHECK(!cancel_requested());
      inner.cancel();
      CHECK(throws_with([] { throw_if_cancelled(); }, "canceled"));
    }
    CHECK(cancel_requested());
  }
  CHECK(!cancel_requested());
  // Another thread has no source of its own.
  {
    const CancelScope a(outer);
    bool other = true;
    std::thread([&other] { other = cancel_requested(); }).join();
    CHECK(!other);
  }
  // An operation asked to stop does not start.
  const CancelScope a(outer);
  CHECK(throws_with([] { rod(6); }, "canceled"));
}

void test_asked_inside() {
  // A source that never says yes is asked inside OCCT's algorithms, and
  // the result is the one made without it.
  const ShapePtr body = rod(6);
  const Clock::time_point start = Clock::now();
  const double plain = volume(*modeled_thread(*body, m10()));
  const Clock::time_point middle = Clock::now();
  CountingSource never(std::numeric_limits<long>::max());
  double asked_volume = 0;
  {
    const CancelScope scope(never);
    asked_volume = volume(*modeled_thread(*body, m10()));
  }
  CHECK(near(asked_volume, plain, 1e-9));
  // Twice per sweep and per cut between the steps; far more inside.
  const long total = never.asked();
  std::printf("cancel: a 6 mm modelled thread asks its source %ld times (%.0f ms; %.0f ms without), "
              "reports progress %ld times\n",
              total, ms(Clock::now() - middle), ms(middle - start), never.progressed_count());
  CHECK(total > 100);
  // Its progress goes to the source as it advances: a watchdog sees that
  // the operation is not stuck (mitcad#82).
  CHECK(never.progressed_count() > 0);

  // Yes halfway through: it stops there.
  CountingSource halfway(total / 2);
  bool cancelled = false;
  try {
    const CancelScope scope(halfway);
    modeled_thread(*body, m10());
  } catch (const Cancelled&) {
    cancelled = true;
  }
  const Clock::time_point end = Clock::now();
  CHECK(cancelled);
  CHECK(halfway.asked() < total);
  CHECK(stops_in_time(ms(end - halfway.first_yes()), "the thread's stop after the first yes"));
}

void test_cancel_tools_in_parallel() {
  // Four rods 20 long on a plate, threaded in one feature: their tools are
  // built at once on all cores (mitcad#843). Cancelled 100 ms in, while
  // they are built, every job stops and the thread throws Cancelled
  // within a second.
  ShapePtr body = extrude("P", {rectangle(1, -10, -10, 110, 20)}, -5, 0);
  ThreadSpec spec = m10();
  spec.faces.clear();
  for (int k = 0; k < 4; ++k) {
    const ShapePtr rod = extrude("R" + std::to_string(k), {circle(k + 2, 30.0 * k, 0, 5)}, 0, 20);
    const BooleanResult joined = boolean(BooleanOp::Join, {body.get()}, *rod);
    CHECK(joined.pieces.size() == 1);
    body = joined.pieces.at(0).shape;
    spec.faces.push_back("R" + std::to_string(k) + ":side(c" + std::to_string(k + 2) + ")");
  }
  CancelFlag flag;
  std::atomic<bool> started{false};
  bool cancelled = false;
  std::exception_ptr other;
  std::thread worker([&] {
    try {
      const CancelScope scope(flag);
      started = true;
      modeled_thread(*body, spec);
    } catch (const Cancelled&) {
      cancelled = true;
    } catch (...) {
      other = std::current_exception();
    }
  });
  while (!started) {
    std::this_thread::yield();
  }
  std::this_thread::sleep_for(std::chrono::milliseconds(100));
  const Clock::time_point requested = Clock::now();
  flag.cancel();
  worker.join();
  const double after = ms(Clock::now() - requested);
  std::printf("cancel: four modelled threads built in parallel stopped %.0f ms after the request\n", after);
  CHECK(cancelled);
  CHECK(!other);
  CHECK(stops_in_time(after, "the four threads' stop after the request"));
}

// A kernel step built within a time (detail::build_within, mitcad#3614):
// with its time up before it starts it stops at once and says so, with
// time to spare it finishes as build() does, and a cancel request of the
// thread still throws Cancelled.
void test_build_within() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(10, 10, 10).Shape();
  const TopoDS_Shape bite = BRepPrimAPI_MakeBox(gp_Pnt(5, 5, 5), 10, 10, 10).Shape();
  const auto cut = [&]() {
    auto made = std::make_unique<BRepAlgoAPI_Cut>();
    NCollection_List<TopoDS_Shape> args;
    args.Append(block);
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(bite);
    made->SetArguments(args);
    made->SetTools(tools);
    return made;
  };
  const auto out_of_time = cut();
  const Clock::time_point start = Clock::now();
  CHECK(!detail::build_within(*out_of_time, 0.0));
  CHECK(stops_in_time(ms(Clock::now() - start), "the step whose time is up"));
  CHECK(!cancel_requested());
  const auto in_time = cut();
  CHECK(detail::build_within(*in_time, 60.0));
  CHECK(in_time->IsDone() && !in_time->HasErrors());
  CHECK(!in_time->Shape().IsNull());
  CancelFlag flag;
  flag.cancel();
  const CancelScope scope(flag);
  const auto cancelled = cut();
  CHECK(throws_with([&] { detail::build_within(*cancelled, 60.0); }, "canceled"));
}

// A plane's section of a body's faces (section_curves, the sketch's section
// snaps; mitcad#4098) asks its source between the faces and inside each
// face's section, gives the same curves when nothing stops it, and stops
// where the source says yes, throwing Cancelled, with the faces after it
// not cut.
void test_section_stops() {
  const ShapePtr threaded = modeled_thread(*rod(6), m10());
  // The plane through the rod's axis cuts every helical face of the thread
  // (at 45 degrees, away from the side's seam).
  const gp_Pnt origin(0, 0, 3);
  const gp_Dir normal(1, 1, 0);
  const std::size_t plain = section_curves(*threaded, "", origin, normal).size();
  CHECK(plain > 0);
  CountingSource never(std::numeric_limits<long>::max());
  std::size_t asked_curves = 0;
  {
    const CancelScope scope(never);
    asked_curves = section_curves(*threaded, "", origin, normal).size();
  }
  CHECK(asked_curves == plain);
  const long total = never.asked();
  std::printf("cancel: the section of a threaded rod's %d faces asks its source %ld times\n",
              threaded->face_count(), total);
  // Once between each two faces at least, and inside their sections.
  CHECK(total > threaded->face_count());

  // Yes halfway through: it stops there.
  CountingSource halfway(total / 2);
  bool cancelled = false;
  try {
    const CancelScope scope(halfway);
    section_curves(*threaded, "", origin, normal);
  } catch (const Cancelled&) {
    cancelled = true;
  }
  const Clock::time_point end = Clock::now();
  CHECK(cancelled);
  CHECK(halfway.asked() < total);
  CHECK(stops_in_time(ms(end - halfway.first_yes()), "the section's stop after the first yes"));

  // Asked to stop before it starts: it cuts nothing.
  CancelFlag flag;
  flag.cancel();
  const CancelScope scope(flag);
  CHECK(throws_with([&] { section_curves(*threaded, "", origin, normal); }, "canceled"));
}

// A body's tight box (bounding_box, mitcad#7744) stops between the faces it
// measures, throwing Cancelled and keeping nothing of the box half made: the
// next one is the box of a body never asked before.
void test_box_stops() {
  const ShapePtr threaded = modeled_thread(*rod(6), m10());
  // Asked at its start, then yes: at the first face.
  CountingSource soon(2);
  bool cancelled = false;
  try {
    const CancelScope scope(soon);
    bounding_box(*threaded);
  } catch (const Cancelled&) {
    cancelled = true;
  }
  const Clock::time_point end = Clock::now();
  CHECK(cancelled);
  CHECK(!threaded->bounds());
  CHECK(stops_in_time(ms(end - soon.first_yes()), "the box's stop after the first yes"));
  const BoundingBox after = bounding_box(*threaded);
  const BoundingBox whole = bounding_box(*modeled_thread(*rod(6), m10()));
  CHECK(!after.empty);
  CHECK(after.min.Distance(whole.min) < 1e-9 && after.max.Distance(whole.max) < 1e-9);
}

} // namespace

void cancel_tests() {
  guarded("test_scopes", test_scopes);
  guarded("test_asked_inside", test_asked_inside);
  guarded("test_cancel_tools_in_parallel", test_cancel_tools_in_parallel);
  guarded("test_build_within", test_build_within);
  guarded("test_section_stops", test_section_stops);
  guarded("test_box_stops", test_box_stops);
}

} // namespace test
