// SPDX-License-Identifier: MIT
// Port patch 8577: a piece of a blend without any width is given up at once
// (W-577). No result changes; the patch saves work only.
//
// ChFi3d_Builder::StoreData orients a blend by its normal at the middle of its
// length, and where that vanishes at 1/3, 1/4, ... of it until the step is below
// the tolerance reached in 2D. Where a rounding's two contacts are one point all
// along (a walk past a chain's end, over faces that run into one another), the
// normal vanishes everywhere: of a piece 7.4 long, reached within 1e-5, 740000
// places were asked before the piece was given up, and 5.6 million of the
// reported design's.
//
// StoreData gets the blend here from an approximation written down below: a strip
// of a given width at each of its columns, beside a plane or on a round way. The
// face counts how often its derivatives are asked for, which is once for each
// place, so nothing depends on the machine's speed.
//
// The boundaries: a normal just within the limit and just over it; a width that
// begins beyond the middle, or lies between two of the places; and a width only
// near the start, where the eleventh place orients the blend as it did before.

#include <cmath>
#include <cstdio>
#include <vector>

#include <Adaptor3d_Surface.hxx>
#include <AppBlend_Approx.hxx>
#include <BRepBlend_Extremity.hxx>
#include <BRepBlend_Line.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <Blend_Point.hxx>
#include <ChFi3d_FilBuilder.hxx>
#include <ChFiDS_SurfData.hxx>
#include <Geom_Surface.hxx>
#include <IntSurf_TypeTrans.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kLong  = 7.4;    // the piece's length
constexpr double kTol3d = 2.5e-5; // what the approximation reached, the reported piece's
constexpr double kTol2d = 1.0e-5; // (the reported one's is 1.3e-6)

// The plane z = 0, which counts how often its derivatives are asked for.
class CountedPlane : public Adaptor3d_Surface {
public:
  bool   IsUPeriodic() const override { return false; }
  bool   IsVPeriodic() const override { return false; }
  gp_Pnt EvalD0(double u, double v) const override { return gp_Pnt(u, v, 0.0); }
  Geom_Surface::ResD1 EvalD1(double u, double v) const override {
    ++asked;
    Geom_Surface::ResD1 result;
    result.Point = gp_Pnt(u, v, 0.0);
    result.D1U   = gp_Vec(1.0, 0.0, 0.0);
    result.D1V   = gp_Vec(0.0, 1.0, 0.0);
    return result;
  }

  mutable int asked = 0;
};

// A strip's width at a place of its length.
struct Column {
  double at;
  double width;
};

// How the strip is made: the angle its way turns by over its length, and the
// weight of each section's middle pole.
struct Shape {
  double turn   = 0.0;
  double weight = 1.0;
};

// The strip as an approximation gives it: each section a parabola's or a conic's
// three poles in the plane, linear from column to column.
class Strip : public AppBlend_Approx {
public:
  Strip(const std::vector<Column>& columns, const Shape& shape)
      : count_(static_cast<int>(columns.size())), poles_(1, 3, 1, count_), weights_(1, 3, 1, count_), u_knots_(1, 2),
        v_knots_(1, count_), u_mults_(1, 2), v_mults_(1, count_), first_(1, count_), second_(1, count_) {
    for (int j = 1; j <= count_; ++j) {
      const Column& column = columns[static_cast<std::size_t>(j - 1)];
      // The way, and the direction across it.
      const double angle  = shape.turn * column.at / kLong;
      const double radius = shape.turn == 0.0 ? 0.0 : kLong / shape.turn;
      const gp_Pnt start  = shape.turn == 0.0
                              ? gp_Pnt(0.0, column.at, 0.0)
                              : gp_Pnt(radius * (std::cos(angle) - 1.0), radius * std::sin(angle), 0.0);
      const gp_Vec across(std::cos(angle), std::sin(angle), 0.0);
      for (int i = 1; i <= 3; ++i) {
        poles_(i, j)   = start.Translated(across * (0.5 * (i - 1) * column.width));
        weights_(i, j) = i == 2 ? shape.weight : 1.0;
      }
      v_knots_(j) = column.at;
      v_mults_(j) = j == 1 || j == count_ ? 2 : 1;
      first_(j)   = gp_Pnt2d(poles_(1, j).X(), poles_(1, j).Y());
      second_(j)  = gp_Pnt2d(poles_(3, j).X(), poles_(3, j).Y());
    }
    u_knots_(1) = 0.0;
    u_knots_(2) = 1.0;
    u_mults_(1) = u_mults_(2) = 3;
  }

  bool IsDone() const override { return true; }
  void SurfShape(int& u_degree, int& v_degree, int& u_poles, int& v_poles, int& u_knots, int& v_knots) const override {
    u_degree = 2;
    v_degree = 1;
    u_poles  = 3;
    v_poles  = count_;
    u_knots  = 2;
    v_knots  = count_;
  }
  void Surface(NCollection_Array2<gp_Pnt>& poles, NCollection_Array2<double>& weights,
               NCollection_Array1<double>& u_knots, NCollection_Array1<double>& v_knots,
               NCollection_Array1<int>& u_mults, NCollection_Array1<int>& v_mults) const override {
    poles   = poles_;
    weights = weights_;
    u_knots = u_knots_;
    v_knots = v_knots_;
    u_mults = u_mults_;
    v_mults = v_mults_;
  }
  int                               UDegree() const override { return 2; }
  int                               VDegree() const override { return 1; }
  const NCollection_Array2<gp_Pnt>& SurfPoles() const override { return poles_; }
  const NCollection_Array2<double>& SurfWeights() const override { return weights_; }
  const NCollection_Array1<double>& SurfUKnots() const override { return u_knots_; }
  const NCollection_Array1<double>& SurfVKnots() const override { return v_knots_; }
  const NCollection_Array1<int>&    SurfUMults() const override { return u_mults_; }
  const NCollection_Array1<int>&    SurfVMults() const override { return v_mults_; }
  int                               NbCurves2d() const override { return 2; }
  void                              Curves2dShape(int& degree, int& poles, int& knots) const override {
    degree = 1;
    poles = knots = count_;
  }
  void Curve2d(const int index, NCollection_Array1<gp_Pnt2d>& poles, NCollection_Array1<double>& knots,
               NCollection_Array1<int>& mults) const override {
    poles = Curve2dPoles(index);
    knots = v_knots_;
    mults = v_mults_;
  }
  int                                 Curves2dDegree() const override { return 1; }
  const NCollection_Array1<gp_Pnt2d>& Curve2dPoles(const int index) const override {
    return index == 1 ? first_ : second_;
  }
  const NCollection_Array1<double>& Curves2dKnots() const override { return v_knots_; }
  const NCollection_Array1<int>&    Curves2dMults() const override { return v_mults_; }
  void                              TolReached(double& tol3d, double& tol2d) const override {
    tol3d = kTol3d;
    tol2d = kTol2d;
  }
  double TolCurveOnSurf(const int) const override { return 1.0e-7; }

private:
  int                          count_;
  NCollection_Array2<gp_Pnt>   poles_;
  NCollection_Array2<double>   weights_;
  NCollection_Array1<double>   u_knots_, v_knots_;
  NCollection_Array1<int>      u_mults_, v_mults_;
  NCollection_Array1<gp_Pnt2d> first_, second_;
};

// Gives the test StoreData, which the walks between two faces end in.
class Builder : public ChFi3d_FilBuilder {
public:
  explicit Builder(const TopoDS_Shape& body) : ChFi3d_FilBuilder(body) {}
  using ChFi3d_Builder::StoreData;
};

struct Stored {
  bool               done;
  int                places; // at which the face's normal was asked for
  TopAbs_Orientation orientation;
};

// The strip given to StoreData as a walk's piece, its first side on the first
// face, or on the second where `reversed`.
Stored stored(const char* what, const std::vector<Column>& columns, const Shape& shape = {}, bool reversed = false) {
  Strip                             strip(columns, shape); // (StoreData scales its knots across.)
  const occ::handle<CountedPlane>   first  = new CountedPlane();
  const occ::handle<CountedPlane>   second = new CountedPlane();
  const occ::handle<BRepBlend_Line> line   = new BRepBlend_Line();
  const int                         last   = static_cast<int>(columns.size());
  const int                         one = reversed ? 3 : 1, other = reversed ? 1 : 3;
  const auto                        extremity = [&](int i, int j) {
    const gp_Pnt& p = strip.SurfPoles()(i, j);
    return BRepBlend_Extremity(p, p.X(), p.Y(), strip.SurfVKnots()(j), 1.0e-7);
  };
  for (const int j : {1, last}) {
    const gp_Pnt& p = strip.SurfPoles()(one, j);
    const gp_Pnt& q = strip.SurfPoles()(other, j);
    line->Append(Blend_Point(p, q, strip.SurfVKnots()(j), p.X(), p.Y(), q.X(), q.Y()));
  }
  line->Set(IntSurf_In, IntSurf_Out);
  line->SetStartPoints(extremity(1, 1), extremity(3, 1));
  line->SetEndPoints(extremity(1, last), extremity(3, last));

  Builder                      builder(BRepPrimAPI_MakeBox(1.0, 1.0, 1.0).Shape());
  occ::handle<ChFiDS_SurfData> data = new ChFiDS_SurfData();
  Stored                       result{};
  result.done = builder.StoreData(data, strip, line, first, second, TopAbs_FORWARD, false, false, false, false, reversed);
  result.places      = first->asked + second->asked;
  result.orientation = data->Orientation();
  std::printf("%s%s: %s after %d places\n", what, reversed ? ", reversed" : "", result.done ? "oriented" : "given up",
              result.places);
  std::fflush(stdout);
  return result;
}

// The reason: a strip without width, straight and on a round way, from either
// side. Before, each was given up after 740000 places.
void test_strip_without_width_is_given_up_at_once() {
  Shape round;
  round.turn = 1.2;
  for (const bool reversed : {false, true}) {
    const Stored straight = stored("no width", {{0.0, 0.0}, {kLong, 0.0}}, {}, reversed);
    CHECK(!straight.done);
    CHECK(straight.places == 1);
    const Stored turned = stored(
        "no width, a round way",
        {{0.0, 0.0}, {0.2 * kLong, 0.0}, {0.45 * kLong, 0.0}, {0.7 * kLong, 0.0}, {kLong, 0.0}}, round, reversed);
    CHECK(!turned.done);
    CHECK(turned.places == 1);
  }
}

// A width where no place is asked: beyond the middle, and between a third and
// the middle. All places from there on have none.
void test_width_that_no_place_meets() {
  const Stored beyond = stored("width beyond the middle", {{0.0, 0.0}, {0.6 * kLong, 0.0}, {kLong, 1.0}});
  CHECK(!beyond.done);
  CHECK(beyond.places == 1);
  const Stored between = stored("width between two places", {{0.0, 0.0},
                                                             {0.36 * kLong, 0.0},
                                                             {0.4 * kLong, 0.5},
                                                             {0.44 * kLong, 0.0},
                                                             {kLong, 0.0}});
  CHECK(!between.done);
  CHECK(between.places == 3);
}

// The normal of a strip of one width w is w over the length its parameter
// across is given: just within the limit, and just over it.
void test_normal_just_within_the_limit_and_just_over_it() {
  const double limit  = kTol3d * kLong;
  const Stored within = stored("0.99 of the limit", {{0.0, 0.99 * limit}, {kLong, 0.99 * limit}});
  CHECK(!within.done);
  CHECK(within.places == 1);
  const Stored over = stored("1.01 of the limit", {{0.0, 1.01 * limit}, {kLong, 1.01 * limit}});
  CHECK(over.done);
  CHECK(over.places == 1);
  CHECK(over.orientation == TopAbs_FORWARD);
}

// A width only within the first tenth: the first place there is the tenth asked,
// 1/11, and orients the blend, as it did without the patch.
void test_width_near_the_start_only() {
  for (const bool reversed : {false, true}) {
    const Stored near = stored("width near the start", {{0.0, 0.5}, {0.1 * kLong, 0.0}, {kLong, 0.0}}, {}, reversed);
    CHECK(near.done);
    CHECK(near.places == 10);
    CHECK(near.orientation == TopAbs_FORWARD);
  }
}

// Sections with a weight, on which the bound is wide: it tells only for a short
// part at the start, and the places before that are asked one by one.
void test_weighted_sections_without_width() {
  Shape conic;
  conic.weight          = 0.9;
  const Stored weighted = stored("no width, weighted", {{0.0, 0.0}, {kLong, 0.0}}, conic);
  CHECK(!weighted.done);
  CHECK(weighted.places < 20000);
}

} // namespace

MITCAD_PORT_TEST("8577", test_strip_without_width_is_given_up_at_once);
MITCAD_PORT_TEST("8577", test_width_that_no_place_meets);
MITCAD_PORT_TEST("8577", test_normal_just_within_the_limit_and_just_over_it);
MITCAD_PORT_TEST("8577", test_width_near_the_start_only);
MITCAD_PORT_TEST("8577", test_weighted_sections_without_width);
