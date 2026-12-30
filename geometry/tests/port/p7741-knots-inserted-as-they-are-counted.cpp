// SPDX-License-Identifier: MIT
// Port patch 7741 (mitcad#7741): a ball joined into a ring swept along an
// ellipse ended MitCad on a damaged heap. The face merge after the union boxed
// a periodic border curve of the ring over a whole turn. The turn's two ends,
// one knot but for the last digits, were inserted into the curve:
// BSplCLib::PrepareInsertKnots counted one new multiplicity and
// BSplCLib::InsertKnots wrote a knot and the degree's poles more, past the
// ends of the arrays made to that count.
//
// - The count against what is inserted, for ends that lie a few last digits
//   beside a knot or each other; the arrays have room to spare, so that the
//   test itself writes nowhere it should not. Before: 5 knots and 11 poles
//   counted, 6 and 16 inserted; or 14 poles counted, 11 inserted.
// - A closed curve, polynomial and rational, over whole turns that start up to
//   six last digits beside each of its knots, and between them: cut to the turn
//   it is the same curve, and its box holds all of it. Before: writes past the
//   arrays at 2 to 5 of the 40 starts beside and between the inner knots; with
//   the count alone mended, 1, 2 and 5 of them (periods 1, 2 pi and 157.3) had
//   a knot too many at the turn's end, or a pole too few at its start.
// - The same cut of a plane curve and, along it, of a surface.
// - Parts of the turn, from beside one knot to beside another, also across the
//   curve's first knot and a turn further on.

#include <array>
#include <cmath>
#include <cstdio>
#include <limits>
#include <vector>

#include <BSplCLib.hxx>
#include <BndLib_Add3dCurve.hxx>
#include <Bnd_Box.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

// The closed curves here: 5 knots, evenly over the period, each of
// multiplicity 2, and so 8 poles.
constexpr int kKnots = 5;
constexpr int kMult  = 2;
constexpr int kPoles = 8;

NCollection_Array1<double> knots_over(double period) {
  NCollection_Array1<double> knots(1, kKnots);
  for (int i = 0; i < kKnots; ++i) {
    knots.SetValue(i + 1, period * i / (kKnots - 1));
  }
  return knots;
}

NCollection_Array1<int> mults() {
  NCollection_Array1<int> all(1, kKnots);
  all.Init(kMult);
  return all;
}

// `value` moved by `steps` last digits.
double beside(double value, int steps) {
  const double towards = steps < 0 ? -std::numeric_limits<double>::max() : std::numeric_limits<double>::max();
  for (int i = 0; i < std::abs(steps); ++i) {
    value = std::nextafter(value, towards);
  }
  return value;
}

struct Insertion {
  const char*         what;
  std::vector<double> add;   // the knots to insert
  std::vector<int>    raise; // to these multiplicities
  int                 knots; // the knots and poles after it
  int                 poles;
  // At the ends of the period: the insertion there goes by the arrays' last
  // places, so they get the length counted, not more.
  bool at_ends;
};

void test_counted_as_inserted() {
  constexpr int    kFive  = 5; // the degree
  constexpr double kTol   = 2.0 * 1.1102230246251565e-16; // two last digits of 0.75
  constexpr double kUnset = -1000.0;
  const std::vector<Insertion> insertions = {
      {"the first within the tolerance of a knot, the second only of the first",
       {beside(0.75, 2), beside(0.75, 4)}, {5, 5}, 5, 11, false},
      {"the second further from the first than the tolerance",
       {beside(0.75, 2), beside(0.75, 5)}, {5, 5}, 6, 16, false},
      {"either side of a knot", {beside(0.75, -2), beside(0.75, 2)}, {5, 5}, 5, 11, false},
      {"one new knot twice", {0.3, beside(0.3, 1)}, {5, 5}, 6, 13, false},
      {"one new knot twice, the second time higher", {0.3, beside(0.3, 1)}, {1, 5}, 6, 13, false},
      {"both ends exactly", {0.0, 1.0}, {5, 5}, 5, 11, true},
      {"both ends, one a little inside", {kTol, 1.0}, {5, 5}, 5, 11, true},
  };
  const NCollection_Array1<double> knots = knots_over(1.0);
  const NCollection_Array1<int>    given = mults();
  NCollection_Array1<double>       poles(1, kPoles);
  poles.Init(1.0); // poles all alike stay so, whatever is inserted
  for (const Insertion& insertion : insertions) {
    const int                  count = static_cast<int>(insertion.add.size());
    NCollection_Array1<double> add(1, count);
    NCollection_Array1<int>    raised(1, count);
    for (int i = 0; i < count; ++i) {
      add.SetValue(i + 1, insertion.add[static_cast<std::size_t>(i)]);
      raised.SetValue(i + 1, insertion.raise[static_cast<std::size_t>(i)]);
    }
    int        nb_poles = 0;
    int        nb_knots = 0;
    const bool taken =
        BSplCLib::PrepareInsertKnots(kFive, true, knots, given, add, &raised, nb_poles, nb_knots, kTol, false);
    CHECK(taken);
    if (!taken) {
      continue;
    }
    const int                  room = insertion.at_ends ? 0 : 20;
    NCollection_Array1<double> new_poles(1, nb_poles + room);
    NCollection_Array1<double> new_knots(1, nb_knots + room);
    NCollection_Array1<int>    new_mults(1, nb_knots + room);
    new_poles.Init(kUnset);
    new_knots.Init(kUnset);
    new_mults.Init(0);
    BSplCLib::InsertKnots(kFive, true, 1, poles, knots, given, add, &raised, new_poles, new_knots, new_mults, kTol,
                          false);
    int set_knots = 0;
    for (int i = 1; i <= new_knots.Length(); ++i) {
      set_knots += new_knots.Value(i) != kUnset ? 1 : 0;
    }
    int  set_poles = 0;
    bool alike     = true;
    for (int i = 1; i <= new_poles.Length(); ++i) {
      if (new_poles.Value(i) != kUnset) {
        ++set_poles;
        alike = alike && std::abs(new_poles.Value(i) - 1.0) < 1e-9;
      }
    }
    std::printf("%s: %d knots and %d poles counted, %d and %d inserted\n", insertion.what, nb_knots, nb_poles,
                set_knots, set_poles);
    CHECK(nb_knots == insertion.knots);
    CHECK(nb_poles == insertion.poles);
    CHECK(set_knots == insertion.knots);
    CHECK(set_poles == insertion.poles);
    CHECK(alike);
  }
}

// The poles of a closed outline some 100 by 60 mm, not symmetric.
constexpr std::array<std::array<double, 2>, kPoles> kOutline = {{{{50.0, -4.0}},
                                                                 {{46.0, 21.0}},
                                                                 {{18.0, 33.0}},
                                                                 {{-21.0, 30.0}},
                                                                 {{-52.0, 12.0}},
                                                                 {{-47.0, -19.0}},
                                                                 {{-9.0, -31.0}},
                                                                 {{31.0, -27.0}}}};
constexpr int kDegree = 3;
constexpr int kPoints = 40; // compared round the turn

double weight(int i) { return i % 2 == 0 ? 1.0 : 0.7; }

occ::handle<Geom_BSplineCurve> closed_curve(double period, bool rational) {
  NCollection_Array1<gp_Pnt> poles(1, kPoles);
  NCollection_Array1<double> weights(1, kPoles);
  for (int i = 0; i < kPoles; ++i) {
    const std::array<double, 2>& at = kOutline[static_cast<std::size_t>(i)];
    poles.SetValue(i + 1, gp_Pnt(at[0], at[1], 5.0 * (i % 3)));
    weights.SetValue(i + 1, weight(i));
  }
  if (rational) {
    return new Geom_BSplineCurve(poles, weights, knots_over(period), mults(), kDegree, true);
  }
  return new Geom_BSplineCurve(poles, knots_over(period), mults(), kDegree, true);
}

// Where the turns start: beside each of the knots, and between two.
std::vector<double> starts(double period) {
  std::vector<double> all;
  for (int k = 0; k < kKnots; ++k) {
    for (int steps = -6; steps <= 6; ++steps) {
      all.push_back(beside(period * k / (kKnots - 1), steps));
    }
  }
  all.push_back(0.4 * period);
  return all;
}

constexpr std::array<double, 3> kPeriods = {1.0, 2.0 * test::kPi, 157.3};

void test_whole_turns_of_a_curve() {
  for (const double period : kPeriods) {
    for (const bool rational : {false, true}) {
      const occ::handle<Geom_BSplineCurve> curve = closed_curve(period, rational);
      int                                  turns = 0;
      int                                  cut_off = 0;
      int                                  outside = 0;
      for (const double start : starts(period)) {
        ++turns;
        const double                         end  = start + period;
        const occ::handle<Geom_BSplineCurve> turn = new Geom_BSplineCurve(*curve);
        turn->Segment(start, end, 0.0);
        Bnd_Box box;
        BndLib_Add3dCurve::Add(GeomAdaptor_Curve(curve), start, end, 0.0, box);
        // (The box is of points along the curve and their greatest deviation;
        // a span left out is tens of mm.)
        box.Enlarge(1.0);
        bool same = std::abs(turn->LastParameter() - end) < 1e-9 * period;
        bool held = !box.IsVoid();
        for (int i = 0; i <= kPoints; ++i) {
          const double at    = start + (end - start) * i / kPoints;
          const gp_Pnt point = curve->Value(at);
          same               = same && turn->Value(at).Distance(point) < 1e-9;
          held               = held && !box.IsOut(point);
        }
        cut_off += same ? 0 : 1;
        outside += held ? 0 : 1;
      }
      std::printf("period %.6g, %s: of %d whole turns %d not the curve, %d past their box\n", period,
                  rational ? "rational" : "polynomial", turns, cut_off, outside);
      CHECK(cut_off == 0);
      CHECK(outside == 0);
    }
  }
}

void test_whole_turns_of_a_plane_curve_and_a_surface() {
  NCollection_Array1<gp_Pnt2d> poles(1, kPoles);
  NCollection_Array2<gp_Pnt>   net(1, kPoles, 1, 2);
  for (int i = 0; i < kPoles; ++i) {
    const std::array<double, 2>& at = kOutline[static_cast<std::size_t>(i)];
    poles.SetValue(i + 1, gp_Pnt2d(at[0], at[1]));
    net.SetValue(i + 1, 1, gp_Pnt(at[0], at[1], 0.0));
    net.SetValue(i + 1, 2, gp_Pnt(at[0], at[1], 20.0));
  }
  NCollection_Array1<double> up_knots(1, 2);
  up_knots.SetValue(1, 0.0);
  up_knots.SetValue(2, 1.0);
  NCollection_Array1<int> up_mults(1, 2);
  up_mults.Init(2);
  for (const double period : kPeriods) {
    const occ::handle<Geom2d_BSplineCurve> curve =
        new Geom2d_BSplineCurve(poles, knots_over(period), mults(), kDegree, true);
    const occ::handle<Geom_BSplineSurface> wall =
        new Geom_BSplineSurface(net, knots_over(period), up_knots, mults(), up_mults, kDegree, 1, true, false);
    int curves_off = 0;
    int walls_off  = 0;
    for (const double start : starts(period)) {
      const double                           end  = start + period;
      const occ::handle<Geom2d_BSplineCurve> turn = new Geom2d_BSplineCurve(*curve);
      turn->Segment(start, end, 0.0);
      const occ::handle<Geom_BSplineSurface> round = new Geom_BSplineSurface(*wall);
      round->Segment(start, end, 0.0, 1.0, 0.0, 0.0);
      double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
      round->Bounds(u1, u2, v1, v2);
      bool curve_same = std::abs(turn->LastParameter() - end) < 1e-9 * period;
      bool wall_same  = std::abs(u2 - u1 - period) < 1e-9 * period;
      for (int i = 0; i <= kPoints; ++i) {
        const double at = start + (end - start) * i / kPoints;
        curve_same      = curve_same && turn->Value(at).Distance(curve->Value(at)) < 1e-9;
        // (A surface's own range starts where it was cut, in the first turn.)
        const double on = u1 + (u2 - u1) * i / kPoints;
        wall_same       = wall_same && round->Value(on, 0.5).Distance(wall->Value(at, 0.5)) < 1e-9;
      }
      curves_off += curve_same ? 0 : 1;
      walls_off += wall_same ? 0 : 1;
    }
    std::printf("period %.6g: %d plane curves and %d surfaces not the whole turn\n", period, curves_off, walls_off);
    CHECK(curves_off == 0);
    CHECK(walls_off == 0);
  }
}

// From a last digit or two beside one knot to beside another: the range is
// that part of the curve, and no further span of it.
void test_parts_of_a_turn() {
  for (const double period : kPeriods) {
    const occ::handle<Geom_BSplineCurve> curve = closed_curve(period, false);
    int                                  parts = 0;
    int                                  off   = 0;
    for (const double turn : {0.0, 1.0}) {
      for (int from = 0; from < kKnots - 1; ++from) {
        for (int spans = 1; spans < kKnots - 1; ++spans) {
          for (const int steps : {-2, -1, 0, 1, 2}) {
            const double first = period * (from + turn * (kKnots - 1)) / (kKnots - 1);
            const double start = beside(first, steps);
            const double end   = beside(first + period * spans / (kKnots - 1), -steps);
            const occ::handle<Geom_BSplineCurve> part = new Geom_BSplineCurve(*curve);
            part->Segment(start, end, 0.0);
            // (A span of a last digit beside a knot may stay: it was asked for.)
            bool same = part->NbKnots() <= spans + 3 && std::abs(part->LastParameter() - end) < 1e-9 * period;
            for (int i = 0; i <= kPoints; ++i) {
              const double at = start + (end - start) * i / kPoints;
              same            = same && part->Value(at).Distance(curve->Value(at)) < 1e-9;
            }
            ++parts;
            off += same ? 0 : 1;
          }
        }
      }
    }
    std::printf("period %.6g: %d of %d parts of a turn not that part\n", period, off, parts);
    CHECK(off == 0);
  }
}

} // namespace

MITCAD_PORT_TEST("7741", test_counted_as_inserted);
MITCAD_PORT_TEST("7741", test_whole_turns_of_a_curve);
MITCAD_PORT_TEST("7741", test_whole_turns_of_a_plane_curve_and_a_surface);
MITCAD_PORT_TEST("7741", test_parts_of_a_turn);
