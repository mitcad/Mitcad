// SPDX-License-Identifier: MIT
// Port patch 6808 (mitcad#6808): several threads may evaluate one offset
// surface at the same time, also where a side of its basis is one point.
//
// There the offset takes its normal from an osculating surface, one per span
// along the side. The lookup kept its last place in the shared list, so that
// threads in it at once came out at another span's surface or past the end of
// the list: a boolean with an offset face crashed in its edge/face step, once
// in some tens of runs (signal 11 in Geom_OsculatingSurface's
// VOsculatingSurface), or got a wrong point without an error.
//
// The basis is a cap of a sphere with 40 spans round its pole, along u and
// along v:
// - the lookup itself (Geom_OffsetSurface::UOsculatingSurface and
//   VOsculatingSurface): every thread gets, for each span, the surface one
//   thread alone gets;
// - the offset's derivative at the pole, against the exact one: the offset of
//   the cap is the cap scaled by (R + d) / R.
// Without the patch the lookups come out wrong or the test crashes.
//
// A span that has no osculating surface has its own, empty, place in the
// list: without it the spans before the last got the next one's. Its test
// needs one thread.

#include <atomic>
#include <cstddef>
#include <cstdio>
#include <thread>
#include <vector>

#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kRadius = 3.0;
constexpr double kOffset = 0.75;
constexpr int kSpans = 40;
constexpr int kThreads = 8;
constexpr int kLookupRounds = 2000;
constexpr int kPointRounds = 50;
constexpr double kNear = 1.0e-8;

struct Cap {
  occ::handle<Geom_BSplineSurface> basis;
  occ::handle<Geom_OffsetSurface> offset;
  bool pole_along_u = true; // the pole is an isoparametric that runs along u
  double pole = 0.0;        // its parameter across
  std::vector<double> at;   // a parameter inside each span along it
};

Cap cap(bool pole_along_u) {
  Cap made;
  made.pole_along_u = pole_along_u;
  const occ::handle<Geom_Surface> sphere = new Geom_SphericalSurface(gp_Ax3(), kRadius);
  made.basis = GeomConvert::SurfaceToBSplineSurface(
      new Geom_RectangularTrimmedSurface(sphere, 0.2, 1.3, 0.7, kPi / 2.0));
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  made.basis->Bounds(u1, u2, v1, v2);
  made.pole = v2;
  for (int i = 1; i < kSpans; ++i) {
    made.basis->InsertUKnot(u1 + (u2 - u1) * i / kSpans, 1, Precision::PConfusion());
  }
  for (int i = 0; i < kSpans; ++i) made.at.push_back(u1 + (u2 - u1) * (i + 0.5) / kSpans);
  // With u and v exchanged the normal is turned over.
  if (!pole_along_u) made.basis->ExchangeUV();
  made.offset = new Geom_OffsetSurface(made.basis, pole_along_u ? kOffset : -kOffset);
  return made;
}

const Geom_BSplineSurface* osculating(const Cap& of, double at) {
  occ::handle<Geom_BSplineSurface> found;
  bool opposite = false;
  const bool has = of.pole_along_u ? of.offset->UOsculatingSurface(at, of.pole, opposite, found)
                                   : of.offset->VOsculatingSurface(of.pole, at, opposite, found);
  return has ? found.get() : nullptr;
}

// Runs work(thread) on every thread at once; the number of failures it counts.
template <typename Work>
int failures_of_threads(const Work& work) {
  std::atomic<int> ready{0};
  std::atomic<int> failures{0};
  std::vector<std::thread> threads;
  for (int t = 0; t < kThreads; ++t) {
    threads.emplace_back([&, t] {
      ++ready;
      while (ready.load() < kThreads) std::this_thread::yield();
      try {
        failures += work(t);
      } catch (const Standard_Failure&) {
        ++failures;
      }
    });
  }
  for (std::thread& thread : threads) thread.join();
  return failures.load();
}

void check_lookups(const char* what, const Cap& of) {
  std::vector<const Geom_BSplineSurface*> alone;
  for (const double at : of.at) alone.push_back(osculating(of, at));
  bool one_each = true;
  for (std::size_t i = 0; i < alone.size(); ++i) {
    if (alone[i] == nullptr || (i > 0 && alone[i] == alone[i - 1])) one_each = false;
  }
  CHECK(one_each);
  const int wrong = failures_of_threads([&](int thread) {
    int bad = 0;
    for (int round = 0; round < kLookupRounds; ++round) {
      for (std::size_t i = 0; i < of.at.size(); ++i) {
        const std::size_t span = (i + static_cast<std::size_t>(thread) * 5) % of.at.size();
        if (osculating(of, of.at[span]) != alone[span]) ++bad;
      }
    }
    return bad;
  });
  std::printf("%s: %d of %d lookups wrong\n", what, wrong,
              kThreads * kLookupRounds * static_cast<int>(of.at.size()));
  std::fflush(stdout);
  CHECK(wrong == 0);
}

void check_points(const char* what, const Cap& of) {
  const double scale = (kRadius + kOffset) / kRadius;
  const int wrong = failures_of_threads([&](int thread) {
    int bad = 0;
    for (int round = 0; round < kPointRounds; ++round) {
      for (std::size_t i = 0; i < of.at.size(); ++i) {
        const double at = of.at[(i + static_cast<std::size_t>(thread) * 5) % of.at.size()];
        const double u = of.pole_along_u ? at : of.pole;
        const double v = of.pole_along_u ? of.pole : at;
        const Geom_Surface::ResD1 got = of.offset->EvalD1(u, v);
        const Geom_Surface::ResD1 base = of.basis->EvalD1(u, v);
        const double off = (gp_Vec(got.Point.XYZ()) - scale * gp_Vec(base.Point.XYZ())).Magnitude() +
                           (got.D1U - scale * base.D1U).Magnitude() + (got.D1V - scale * base.D1V).Magnitude();
        if (!(off < kNear)) ++bad;
      }
    }
    return bad;
  });
  std::printf("%s: %d of %d points wrong\n", what, wrong,
              kThreads * kPointRounds * static_cast<int>(of.at.size()));
  std::fflush(stdout);
  CHECK(wrong == 0);
}

void test_threads_look_up_the_osculating_surfaces_of_one_offset() {
  check_lookups("the pole along u", cap(true));
  check_lookups("the pole along v", cap(false));
}

void test_threads_evaluate_one_offset_at_its_pole() {
  check_points("the pole along u", cap(true));
  check_points("the pole along v", cap(false));
}

// S(u, v) = P - t T(u) + t^2 R(u) towards the pole P at v = 2, t = 2 - v: T
// is the same for the whole first span along u, which has no osculating
// surface there (the next to last poles are one point), and turns in the
// second, which has one. In the first span the normal at the pole is square to
// R'(u) = (-u, 2 (1 - u), 0) and to the z axis, in the second it is the y axis.
void test_a_span_without_an_osculating_surface_keeps_its_place() {
  const gp_Pnt row[4][4] = {
      {gp_Pnt(0, 0, 0), gp_Pnt(0, 0, 0), gp_Pnt(0, 0, 0), gp_Pnt(0, 0, 0)},
      {gp_Pnt(1, 0, 1), gp_Pnt(1, 1, 1), gp_Pnt(0, 1, 1), gp_Pnt(-1, 0, 1)},
      {gp_Pnt(0, 0, 3), gp_Pnt(0, 0, 3), gp_Pnt(0, 0, 3), gp_Pnt(-1, 0, 3)},
      {gp_Pnt(0, 0, 4), gp_Pnt(0, 0, 4), gp_Pnt(0, 0, 4), gp_Pnt(0, 0, 4)}};
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 4);
  for (int j = 0; j < 4; ++j) {
    for (int i = 0; i < 4; ++i) poles.SetValue(i + 1, j + 1, row[j][i]);
  }
  NCollection_Array1<double> knots(1, 3);
  NCollection_Array1<int> mults(1, 3);
  for (int i = 1; i <= 3; ++i) {
    knots.SetValue(i, i - 1.0);
    mults.SetValue(i, i == 2 ? 1 : 3);
  }
  const occ::handle<Geom_BSplineSurface> basis = new Geom_BSplineSurface(poles, knots, knots, mults, mults, 2, 2);
  const double distance = 0.1;
  const occ::handle<Geom_OffsetSurface> offset = new Geom_OffsetSurface(basis, distance);
  for (const double u : {0.2, 0.5, 0.9, 1.1, 1.5}) {
    gp_Vec normal(0.0, 1.0, 0.0);
    if (u < 1.0) normal = gp_Vec(2.0 * (1.0 - u), u, 0.0).Normalized();
    const double off = offset->EvalD0(u, 2.0).Distance(gp_Pnt(0.0, 0.0, 4.0).Translated(distance * normal));
    std::printf("u %.1f: off by %.3g\n", u, off);
    CHECK(off < kNear);
  }
}

} // namespace

MITCAD_PORT_TEST("6808", test_threads_look_up_the_osculating_surfaces_of_one_offset);
MITCAD_PORT_TEST("6808", test_threads_evaluate_one_offset_at_its_pole);
MITCAD_PORT_TEST("6808", test_a_span_without_an_osculating_surface_keeps_its_place);
