// SPDX-License-Identifier: MIT
// Port patch 8780 (W-780): the box of a periodic border, cut to a whole turn
// that starts five last digits past a knot, read past the cut curve's flat
// knots. The cut curve's last span is one last digit long. At its start
// BSplCLib::LocateParameter, which steps over spans no longer than that, went
// on over the repetitions of the last knot to the array's end, 16 of 16, where
// the last span begins at 12; BSplCLib_CacheParams took the span's length from
// the number after it.
//
// - The span found, among flat knots and among knots with multiplicities, for
//   the reported knots and for two spans of a last digit at the end. The
//   boundaries, the same before: the last span two last digits long, and one
//   of a last digit with a longer one after it, which is stepped over.
// - The cut curves themselves, in space and in the plane, polynomial and
//   rational: their points at each of their knots are the closed curve's.
//
// The arrays handed in lie in a longer one here, with the last knot once more
// behind them: a read past their end is defined, and gives a span of no length.

#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <utility>
#include <vector>

#include <BSplCLib.hxx>
#include <BSplCLib_Cache.hxx>
#include <BSplCLib_CacheParams.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <Standard_Handle.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

constexpr int kDegree = 3;

// `value` moved by `steps` last digits.
double beside(double value, int steps) {
  const double towards = steps < 0 ? -std::numeric_limits<double>::max() : std::numeric_limits<double>::max();
  for (int i = 0; i < std::abs(steps); ++i) {
    value = std::nextafter(value, towards);
  }
  return value;
}

// Knots counted from 1, with the last of them once more behind the end.
class Knots {
public:
  explicit Knots(std::vector<double> values)
      : m_values(std::move(values)), m_count(static_cast<int>(m_values.size())) {
    m_values.push_back(m_values.back());
  }
  int                        count() const { return m_count; }
  NCollection_Array1<double> array() const { return NCollection_Array1<double>(m_values.front(), 1, m_count); }

private:
  std::vector<double> m_values;
  int                 m_count;
};

struct Case {
  const char*                         what;
  std::vector<std::pair<double, int>> knots; // each with its multiplicity
  double                              at;
  int                                 flat;  // the span found among the flat knots
  int                                 knot;  // and among those with multiplicities
};

void test_span_found() {
  const double            turn  = 2.0 * test::kPi;
  const double            start = beside(turn / 4, 5);
  const double            knot  = turn / 4 + turn; // the one beside the start, a turn on
  const double            end   = start + turn;
  const std::vector<Case> cases = {
      {"the reported border, before its last span",
       {{start, 4}, {turn / 2, 2}, {turn * 3 / 4, 2}, {turn, 2}, {knot, 2}, {end, 4}}, knot, 12, 5},
      {"at its end",
       {{start, 4}, {turn / 2, 2}, {turn * 3 / 4, 2}, {turn, 2}, {knot, 2}, {end, 4}}, end, 12, 5},
      {"two spans of a last digit at the end",
       {{0.0, 4}, {1.0, 2}, {2.0, 1}, {beside(2.0, 1), 1}, {beside(2.0, 2), 4}}, 2.0, 8, 4},
      {"the last span two last digits long", {{0.0, 4}, {1.0, 2}, {2.0, 2}, {beside(2.0, 2), 4}}, 2.0, 8, 3},
      {"a span of a last digit before a longer one",
       {{0.0, 4}, {1.0, 2}, {beside(1.0, 1), 2}, {2.0, 4}}, 1.0, 8, 3},
  };
  CHECK(end == beside(knot, 1)); // the reported case is what it says
  for (const Case& one : cases) {
    std::vector<double>     flat_values;
    std::vector<double>     values;
    NCollection_Array1<int> mults(1, static_cast<int>(one.knots.size()));
    for (const std::pair<double, int>& given : one.knots) {
      values.push_back(given.first);
      mults.SetValue(static_cast<int>(values.size()), given.second);
      flat_values.insert(flat_values.end(), static_cast<std::size_t>(given.second), given.first);
    }
    const Knots                      flat(flat_values);
    const Knots                      knots(values);
    const NCollection_Array1<double> flat_array = flat.array();
    const NCollection_Array1<double> array      = knots.array();

    int    among_flat  = 0;
    int    among_knots = 0;
    double found       = 0.0;
    BSplCLib::LocateParameter(kDegree, flat_array, BSplCLib::NoMults(), one.at, false, among_flat, found);
    BSplCLib::LocateParameter(kDegree, array, &mults, one.at, false, among_knots, found);
    std::printf("%s: span %d of %d flat knots, %d of %d knots\n", one.what, among_flat, flat.count(), among_knots,
                knots.count());
    CHECK(among_flat == one.flat);
    CHECK(among_knots == one.knot);

    // What a cache of the curve, or of a surface along it, makes of it.
    BSplCLib_CacheParams cache(kDegree, false, flat_array);
    double               at = one.at;
    cache.LocateParameter(at, flat_array);
    CHECK(cache.SpanIndex == one.flat);
    CHECK(cache.SpanStart == flat_array.Value(one.flat));
    CHECK(cache.SpanLength > 0.0);
  }
}

// A closed outline some 100 by 60 mm: 5 knots, evenly over the period, each of
// multiplicity 2, and so 8 poles.
constexpr int kKnots = 5;
constexpr int kPoles = 8;
constexpr std::array<std::array<double, 2>, kPoles> kOutline = {{{{50.0, -4.0}},
                                                                 {{46.0, 21.0}},
                                                                 {{18.0, 33.0}},
                                                                 {{-21.0, 30.0}},
                                                                 {{-52.0, 12.0}},
                                                                 {{-47.0, -19.0}},
                                                                 {{-9.0, -31.0}},
                                                                 {{31.0, -27.0}}}};

gp_Pnt   pole(const std::array<double, 2>& at, const gp_Pnt*) { return gp_Pnt(at[0], at[1], 0.1 * at[0]); }
gp_Pnt2d pole(const std::array<double, 2>& at, const gp_Pnt2d*) { return gp_Pnt2d(at[0], at[1]); }

template <typename Curve, typename Point>
occ::handle<Curve> closed_curve(double period, bool rational) {
  NCollection_Array1<Point>  poles(1, kPoles);
  NCollection_Array1<double> weights(1, kPoles);
  for (int i = 0; i < kPoles; ++i) {
    poles.SetValue(i + 1, pole(kOutline[static_cast<std::size_t>(i)], static_cast<const Point*>(nullptr)));
    weights.SetValue(i + 1, i % 2 == 0 ? 1.0 : 0.7);
  }
  NCollection_Array1<double> knots(1, kKnots);
  NCollection_Array1<int>    mults(1, kKnots);
  mults.Init(2);
  for (int i = 0; i < kKnots; ++i) {
    knots.SetValue(i + 1, period * i / (kKnots - 1));
  }
  if (rational) {
    return new Curve(poles, weights, knots, mults, kDegree, true);
  }
  return new Curve(poles, knots, mults, kDegree, true);
}

template <typename Curve, typename Point>
void check_turns(const char* what) {
  for (const double period : {1.0, 2.0 * test::kPi, 157.3}) {
    for (const bool rational : {false, true}) {
      const occ::handle<Curve> closed    = closed_curve<Curve, Point>(period, rational);
      int                      turns     = 0;
      int                      with_last = 0; // whose last span is a last digit
      int                      off       = 0;
      for (int k = 1; k < kKnots - 1; ++k) {
        for (int steps = -6; steps <= 6; ++steps) {
          const double             start = beside(period * k / (kKnots - 1), steps);
          const occ::handle<Curve> turn  = new Curve(*closed);
          turn->Segment(start, start + period, 0.0);
          std::vector<double> values;
          for (int i = 1; i <= turn->KnotSequence().Length(); ++i) {
            values.push_back(turn->KnotSequence().Value(i));
          }
          const Knots                      flat(values);
          const NCollection_Array1<double> array  = flat.array();
          const double                     before = turn->Knot(turn->NbKnots() - 1);
          ++turns;
          with_last += turn->LastParameter() <= beside(before, 1) ? 1 : 0;
          bool same = true;
          for (int i = 1; i <= turn->NbKnots(); ++i) {
            const double                      at = turn->Knot(i);
            const occ::handle<BSplCLib_Cache> cache =
                new BSplCLib_Cache(kDegree, false, array, turn->Poles(), turn->Weights());
            cache->BuildCache(at, array, turn->Poles(), turn->Weights());
            Point point;
            cache->D0(at, point);
            // (A point that is none is no nearer than anything.)
            same = same && point.Distance(closed->Value(at)) < 1e-9;
          }
          off += same ? 0 : 1;
        }
      }
      std::printf("%s, period %.6g, %s: %d of %d turns end with a span of a last digit, %d are not the curve\n", what,
                  period, rational ? "rational" : "polynomial", with_last, turns, off);
      CHECK(with_last > 0);
      CHECK(off == 0);
    }
  }
}

void test_points_of_cut_curves() {
  check_turns<Geom_BSplineCurve, gp_Pnt>("curve");
  check_turns<Geom2d_BSplineCurve, gp_Pnt2d>("plane curve");
}

} // namespace

MITCAD_PORT_TEST("8780", test_span_found);
MITCAD_PORT_TEST("8780", test_points_of_cut_curves);
