// SPDX-License-Identifier: MIT
// Port patch 6808 (mitcad#6808): an offset surface whose basis has a side that
// is one point is read by several threads at once.
//
// On such a side the offset takes its normal from an osculating surface, one
// for each knot span along the side (Geom_OsculatingSurface). They were held in
// NCollection_Sequences, whose Value() const writes the place it read last. The
// threads of a boolean evaluate one and the same surface, and a place put
// together from two threads' writes led off the end of the list (a crash in
// NCollection_BaseSequence::Find) or to another span's surface, with no error.
//
// The surface: a fan of 20 cubic spans round the point it starts from, waved
// across, so that each span has an osculating surface of its own. Four threads
// read it from a different span each time, and each answer must be the one a
// single thread got before them. Without the patch the program crashes or
// counts wrong answers.

#include <array>
#include <atomic>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <functional>
#include <thread>
#include <vector>

#include <GeomAdaptor_Surface.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Standard_Failure.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr int kSpans = 20;
constexpr int kThreads = 4;
constexpr double kOffset = 0.75;

// The side u = 0 is the origin; v runs over [0, kSpans], a knot at each whole
// number.
occ::handle<Geom_BSplineSurface> fan() {
  const int nb_v = kSpans + 3;
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, nb_v);
  for (int i = 1; i <= 4; ++i) {
    for (int j = 1; j <= nb_v; ++j) {
      const double radius = 2.0 * (i - 1);
      const double angle = 1.5 * (j - 1) / (nb_v - 1);
      poles(i, j) = gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), 0.2 * radius * std::sin(1.7 * j));
    }
  }
  NCollection_Array1<double> u_knots(1, 2);
  NCollection_Array1<int> u_mults(1, 2);
  u_knots(1) = 0.0;
  u_knots(2) = 1.0;
  u_mults.Init(4);
  NCollection_Array1<double> v_knots(1, kSpans + 1);
  NCollection_Array1<int> v_mults(1, kSpans + 1);
  v_mults.Init(1);
  for (int k = 1; k <= kSpans + 1; ++k) v_knots(k) = k - 1;
  v_mults(1) = 4;
  v_mults(kSpans + 1) = 4;
  return new Geom_BSplineSurface(poles, u_knots, v_knots, u_mults, v_mults, 3, 3);
}

double middle_of(int span) { return span + 0.5; }

// The span a thread reads at its `turn`: far from the one before, and each
// thread on a way of its own.
int span_at(int thread, int turn) { return (7 * turn + 5 * thread + (turn / kSpans) * (thread + 1)) % kSpans; }

// How many of `turns` answers of each thread are wrong, all begun together.
int wrong_answers(int turns, const std::function<std::function<bool(int)>()>& reader_of_a_thread) {
  std::atomic<int> ready(0);
  std::atomic<int> wrong(0);
  std::vector<std::thread> threads;
  for (int t = 0; t < kThreads; ++t) {
    threads.emplace_back([&, t]() {
      const std::function<bool(int)> right = reader_of_a_thread();
      ++ready;
      while (ready.load() < kThreads) std::this_thread::yield();
      int mine = 0;
      for (int turn = 0; turn < turns; ++turn) {
        try {
          if (!right(span_at(t, turn))) ++mine;
        } catch (const Standard_Failure&) {
          ++mine;
        }
      }
      wrong += mine;
    });
  }
  for (std::thread& thread : threads) thread.join();
  return wrong.load();
}

void test_osculating_surface_of_a_span_asked_by_several_threads() {
  const occ::handle<Geom_OffsetSurface> offset = new Geom_OffsetSurface(fan(), kOffset);
  std::array<occ::handle<Geom_BSplineSurface>, kSpans> alone;
  for (int span = 0; span < kSpans; ++span) {
    bool opposite = false;
    CHECK(offset->VOsculatingSurface(0.0, middle_of(span), opposite, alone[static_cast<std::size_t>(span)]));
    CHECK(!alone[static_cast<std::size_t>(span)].IsNull());
    if (span > 0) CHECK(alone[static_cast<std::size_t>(span)] != alone[static_cast<std::size_t>(span - 1)]);
  }
  const int wrong = wrong_answers(200000, [&]() {
    return [&](int span) {
      bool opposite = false;
      occ::handle<Geom_BSplineSurface> got;
      return offset->VOsculatingSurface(0.0, middle_of(span), opposite, got) &&
             got == alone[static_cast<std::size_t>(span)];
    };
  });
  std::printf("the osculating surface of another span: %d of %d answers\n", wrong, kThreads * 200000);
  CHECK(wrong == 0);
}

// As the edge/face step of a boolean does: a GeomAdaptor_Surface for each
// thread, over the one surface of the face.
void test_offset_evaluated_at_its_point_by_several_threads() {
  const occ::handle<Geom_Surface> offset = new Geom_OffsetSurface(fan(), kOffset);
  std::array<Geom_Surface::ResD2, kSpans> alone;
  const GeomAdaptor_Surface first(offset);
  for (int span = 0; span < kSpans; ++span) {
    alone[static_cast<std::size_t>(span)] = first.EvalD2(0.0, middle_of(span));
    // The side is the origin, so its offset lies kOffset from it.
    CHECK_NEAR_TOL(alone[static_cast<std::size_t>(span)].Point.Distance(gp_Pnt()), kOffset, 1.0e-9);
  }
  const int wrong = wrong_answers(20000, [&]() {
    const occ::handle<GeomAdaptor_Surface> adaptor = new GeomAdaptor_Surface(offset);
    return [&alone, adaptor](int span) {
      const Geom_Surface::ResD2 got = adaptor->EvalD2(0.0, middle_of(span));
      const Geom_Surface::ResD2& want = alone[static_cast<std::size_t>(span)];
      return got.Point.Distance(want.Point) < 1.0e-9 && (got.D1U - want.D1U).Magnitude() < 1.0e-9 &&
             (got.D1V - want.D1V).Magnitude() < 1.0e-9 && (got.D2UV - want.D2UV).Magnitude() < 1.0e-9;
    };
  });
  std::printf("the offset at its point: %d of %d answers are another span's\n", wrong, kThreads * 20000);
  CHECK(wrong == 0);
}

MITCAD_PORT_TEST("6808", test_osculating_surface_of_a_span_asked_by_several_threads);
MITCAD_PORT_TEST("6808", test_offset_evaluated_at_its_point_by_several_threads);

} // namespace
