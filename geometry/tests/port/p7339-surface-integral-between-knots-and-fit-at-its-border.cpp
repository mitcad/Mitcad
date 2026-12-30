// SPDX-License-Identifier: MIT
// Port patches 7339 (mitcad#7339): work that gave nothing to the result, taken
// out of the integration of a face and out of the fit of a curve.
//
// - BRepGProp_Gauss takes an edge in parts between the surface's knots along v.
//   The body is a wavy sheet of 50 spans, 50 long and 10 wide, raised by 7: its
//   straight long edges are one span of their own and run over all 50 of the
//   surface's. Whatever the waves, it holds its footprint times its height,
//   3500 mm3. Integrated in one go an edge has a kink at each of the surface's
//   knots: it was halved into 157 to 300 parts of up to 61 points to close in
//   on them and, asked for 1e-7, the body was still 5.5e-5 mm3 off (1.6e-8
//   relative). In parts between the knots it is exact at once.
// - AppCont_LeastSquare looks at each end of a fit for a jump of the parameters
//   (FixSingleBorderPoint), and takes what it finds only where that lies more
//   than 0.1 from the end's own point. It went on for 14 points an end, whatever
//   the first ones said: 47 points for a fit of degree 8 that needs 19. A curve
//   without a jump is asked for a few points an end now; one that jumps at its
//   end still ends where it comes from.
//
// The limits both patches add are derived in their headers; each has a case
// just inside and one just outside it (mitcad#7763). How an edge was divided
// shows in the places its curve on the face is asked for (AskedAlongV).
//
// A knot exactly at a quarter or the middle of an edge, where the integration
// looks at it, is a limit of its parts as any other (mitcad#7768).

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <vector>

#include <AppCont_Function.hxx>
#include <AppCont_LeastSquare.hxx>
#include <AppParCurves_MultiCurve.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepGProp.hxx>
#include <BRepGProp_Domain.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepGProp_Sinert.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Standard_NotImplemented.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "port_test.hpp"

namespace {

// A sheet over [0, kSpans] x [0, 10] on a surface of kSpans spans of degree 3
// along v, waved up and down, raised by 7.
constexpr int kSpans = 50;

TopoDS_Shape raised_wavy_sheet() {
  constexpr int kDegree = 3;
  constexpr int kPoles = kSpans + kDegree;
  NCollection_Array1<double> u_knots(1, 2);
  u_knots(1) = 0.0;
  u_knots(2) = 1.0;
  NCollection_Array1<int> u_mults(1, 2);
  u_mults.Init(2);
  NCollection_Array1<double> v_knots(1, kSpans + 1);
  NCollection_Array1<int> v_mults(1, kSpans + 1);
  v_mults.Init(1);
  v_mults(1) = kDegree + 1;
  v_mults(kSpans + 1) = kDegree + 1;
  for (int i = 0; i <= kSpans; ++i) {
    v_knots(i + 1) = i;
  }
  NCollection_Array2<gp_Pnt> poles(1, 2, 1, kPoles);
  for (int j = 0; j < kPoles; ++j) {
    // The average of the pole's three inner knots, so that x is v itself.
    double x = 0.0;
    for (int k = 1; k <= kDegree; ++k) {
      x += std::clamp(j + k - kDegree, 0, kSpans) / static_cast<double>(kDegree);
    }
    const double wave = 20.0 + 3.0 * std::sin(1.7 * j);
    poles(1, j + 1) = gp_Pnt(x, 0.0, wave);
    poles(2, j + 1) = gp_Pnt(x, 10.0, wave + std::cos(2.3 * j));
  }
  const occ::handle<Geom_BSplineSurface> sheet =
      new Geom_BSplineSurface(poles, u_knots, v_knots, u_mults, v_mults, 1, kDegree);
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(sheet, 1e-7).Face(), gp_Vec(0.0, 0.0, 7.0)).Shape();
}

void test_edge_over_many_spans_integrated_between_the_knots() {
  const TopoDS_Shape body = raised_wavy_sheet();
  CHECK(port::valid(body));
  constexpr double kExact = kSpans * 10.0 * 7.0;
  for (const double asked : {1e-7, 1e-9}) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(body, props, asked);
    const double off = std::abs(std::abs(props.Mass()) - kExact) / kExact;
    std::printf("  a raised sheet of %d spans, asked for %g: volume %.9f, %.3g off\n", kSpans, asked, props.Mass(),
                off);
    CHECK(off <= 1e-9);
  }
}

// The curve (u, t) on a face, an edge straight along v whose parameter is v
// itself, or the end less v once it is reversed. Keeps the v its derivative is
// asked for at: the points of the integration, and the steps that look for a
// knot. A copy keeps them in the same list: the integration reverses one of an
// edge that the face runs through backwards.
class AskedAlongV : public Geom2d_Curve {
 public:
  AskedAlongV(double u, double end) : u_(u), end_(end), asked_(std::make_shared<std::vector<double>>()) {}

  void Reverse() override { falls_ = !falls_; }
  double ReversedParameter(const double t) const override { return end_ - t; }
  double FirstParameter() const override { return 0.0; }
  double LastParameter() const override { return end_; }
  bool IsClosed() const override { return false; }
  bool IsPeriodic() const override { return false; }
  GeomAbs_Shape Continuity() const override { return GeomAbs_CN; }
  bool IsCN(const int) const override { return true; }

  gp_Pnt2d EvalD0(const double t) const override { return gp_Pnt2d(u_, falls_ ? end_ - t : t); }
  ResD1 EvalD1(const double t) const override {
    ResD1 result;
    result.Point = EvalD0(t);
    result.D1 = EvalDN(t, 1);
    asked_->push_back(result.Point.Y());
    return result;
  }
  ResD2 EvalD2(const double t) const override {
    ResD2 result;
    result.Point = EvalD0(t);
    result.D1 = EvalDN(t, 1);
    result.D2 = EvalDN(t, 2);
    return result;
  }
  ResD3 EvalD3(const double t) const override {
    ResD3 result;
    result.Point = EvalD0(t);
    result.D1 = EvalDN(t, 1);
    result.D2 = EvalDN(t, 2);
    result.D3 = EvalDN(t, 3);
    return result;
  }
  gp_Vec2d EvalDN(const double, const int n) const override {
    return gp_Vec2d(0.0, n == 1 ? (falls_ ? -1.0 : 1.0) : 0.0);
  }

  void Transform(const gp_Trsf2d&) override { throw Standard_NotImplemented("AskedAlongV: not moved"); }
  occ::handle<Geom2d_Geometry> Copy() const override {
    const occ::handle<AskedAlongV> copy = new AskedAlongV(u_, end_);
    copy->falls_ = falls_;
    copy->asked_ = asked_;
    return occ::handle<Geom2d_Geometry>(copy);
  }

  void forget() { asked_->clear(); }
  // How often it was asked for a v between the two.
  int asked_between(double from, double to) const {
    return static_cast<int>(
        std::count_if(asked_->begin(), asked_->end(), [=](double v) { return v > from && v < to; }));
  }

  DEFINE_STANDARD_RTTI_INLINE(AskedAlongV, Geom2d_Curve)

 private:
  double u_;
  double end_;
  bool falls_ = false;
  std::shared_ptr<std::vector<double>> asked_;
};

// The area of a flat sheet, 10 wide and as long as its knots along v, integrated
// to `precision`; the edge at its far side, u = 1, along which v rises, is the
// curve returned. With `falling` it is the edge at u = 0, which the face runs
// through the other way: it adds nothing to the area, but is divided the same.
occ::handle<AskedAlongV> flat_sheet_measured(const std::vector<double>& knots, int degree, double precision,
                                             bool falling = false) {
  const int count = static_cast<int>(knots.size());
  const double length = knots.back();
  NCollection_Array1<double> u_knots(1, 2);
  u_knots(1) = 0.0;
  u_knots(2) = 1.0;
  NCollection_Array1<int> u_mults(1, 2);
  u_mults.Init(2);
  NCollection_Array1<double> v_knots(1, count);
  NCollection_Array1<int> v_mults(1, count);
  v_mults.Init(1);
  v_mults(1) = degree + 1;
  v_mults(count) = degree + 1;
  std::vector<double> flat(static_cast<std::size_t>(degree), 0.0);
  for (int i = 0; i < count; ++i) {
    v_knots(i + 1) = knots[static_cast<std::size_t>(i)];
    flat.push_back(knots[static_cast<std::size_t>(i)]);
  }
  flat.insert(flat.end(), static_cast<std::size_t>(degree), length);
  const int pole_count = count + degree - 1;
  NCollection_Array2<gp_Pnt> poles(1, 2, 1, pole_count);
  for (int j = 0; j < pole_count; ++j) {
    // The average of the pole's inner knots, so that x is v itself.
    double x = 0.0;
    for (int k = 1; k <= degree; ++k) {
      x += flat[static_cast<std::size_t>(j + k)] / degree;
    }
    poles(1, j + 1) = gp_Pnt(x, 0.0, 0.0);
    poles(2, j + 1) = gp_Pnt(x, 10.0, 0.0);
  }
  const occ::handle<Geom_BSplineSurface> sheet =
      new Geom_BSplineSurface(poles, u_knots, v_knots, u_mults, v_mults, 1, degree);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(sheet, 1e-7).Face();
  const double side = falling ? 0.0 : 1.0;
  const occ::handle<AskedAlongV> curve = new AskedAlongV(side, length);
  int replaced = 0;
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> on_face = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (std::abs(on_face->Value(0.5 * (first + last)).X() - side) < 0.25) {
      BRep_Builder().UpdateEdge(edge, curve, face, 1e-7);
      ++replaced;
    }
  }
  CHECK(replaced == 1);
  BRepGProp_Face surface(face);
  BRepGProp_Domain edges(face);
  curve->forget();
  const BRepGProp_Sinert integral(surface, edges, gp_Pnt(0.0, 0.0, 0.0), precision);
  CHECK_NEAR_TOL(std::abs(integral.Mass()), 10.0 * length, 1e-9);
  return curve;
}

// The points of a part: the greater of 9 and what the surface takes along u.
// The integral is taken with them and with two thirds as many beside them.
void test_part_of_an_edge_takes_the_points_of_a_span() {
  struct Case {
    int degree;
    double precision;
    int asked;
  };
  // Along u 8 points, fewer than 9: 9 and 6. Along u 10, more than 9: 10 and 7.
  for (const Case& c : {Case{3, 1e-9, 15}, Case{5, 1e-7, 17}}) {
    const occ::handle<AskedAlongV> edge =
        flat_sheet_measured({0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.3}, c.degree, c.precision);
    const int asked = edge->asked_between(4.0 + 1e-6, 5.0 - 1e-6);
    std::printf("  degree %d, asked for %g: %d points in a span\n", c.degree, c.precision, asked);
    CHECK(asked == c.asked);
  }
}

// The edge is looked at at its quarters, 2, 4 and 6: a knot lies at 2, between
// spans of 0.7 and 2.9. A part ends there, so each span has a part of its own.
// Without that limit one part goes over both, and few of its 15 points lie in the
// short one. Along the falling edge the knot is at the last of the three places,
// and the search for the knot at 1.3 comes to 1.3 less a rounding: it ends there,
// and does not close in on it anew through the short span.
void test_knot_at_a_quarter_of_an_edge_is_a_limit() {
  for (const bool falling : {false, true}) {
    const occ::handle<AskedAlongV> edge = flat_sheet_measured({0.0, 1.3, 2.0, 4.9, 8.0}, 3, 1e-9, falling);
    const int before = edge->asked_between(1.3 + 1e-6, 2.0 - 1e-6);
    const int after = edge->asked_between(2.0 + 1e-6, 4.9 - 1e-6);
    std::printf("  a knot at a quarter of an edge that %s: %d points in the span before it, %d after\n",
                falling ? "falls" : "rises", before, after);
    CHECK(before == 15);
    CHECK(after == 15);
  }
}

// Two limits nearer to each other than 1e-10 of the edge's range are one.
void test_limits_of_an_edge_that_are_one() {
  constexpr double kLength = 8.3;
  for (const double apart : {0.9e-10 * kLength, 1.1e-10 * kLength}) {
    const occ::handle<AskedAlongV> edge =
        flat_sheet_measured({0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 5.0 + apart, 6.0, 7.0, kLength}, 3, 1e-9);
    const int asked = edge->asked_between(5.0 + 0.01 * apart, 5.0 + 0.99 * apart);
    std::printf("  two knots %.3g of the edge apart: %d points between them\n", apart / kLength, asked);
    CHECK(asked == (apart < 1e-10 * kLength ? 0 : 15));
  }
}

// A crossing is found when a step is at most 1e-14 of the parameter. The third
// quarter of the edge is looked through from its middle, 5, for a knot beside it;
// its parameters go up to 6, so the limit is 6e-14.
void test_crossing_of_a_knot_is_found() {
  for (const double beside : {5.7e-14, 6.4e-14}) {
    const occ::handle<AskedAlongV> edge = flat_sheet_measured({0.0, 1.3, 3.3, 5.0 + beside, 7.3, 8.0}, 3, 1e-9);
    const int asked = edge->asked_between(5.0 - 1e-12, 5.0 + 1e-12);
    std::printf("  a knot %.3g beside the first place looked at: %d looks\n", beside, asked);
    CHECK(asked == (beside < 6e-14 ? 1 : 2));
  }
}

// An edge of 976 limits is taken in its 975 parts, one of 977 as a whole.
void test_most_parts_an_edge_is_taken_in() {
  for (const int crossed : {974, 975}) {
    std::vector<double> knots;
    for (int i = 0; i <= crossed; ++i) {
      knots.push_back(i);
    }
    knots.push_back(crossed + 1.3);
    const occ::handle<AskedAlongV> edge = flat_sheet_measured(knots, 3, 1e-9);
    const int asked = edge->asked_between(400.0 + 1e-6, 401.0 - 1e-6);
    std::printf("  an edge over %d knots: %d points in a span\n", crossed, asked);
    // As a whole the edge has at most 61 and 41 points over all its spans.
    CHECK(crossed == 974 ? asked == 15 : asked <= 2);
  }
}

// The curve (t, t^2) over [0, 1]; with `jumps` its very last point lies 6 back,
// as a parameter that starts anew at a seam. Counts the points it is asked for.
class Parabola : public AppCont_Function {
 public:
  explicit Parabola(bool jumps) : jumps_(jumps) {
    myNbPnt = 0;
    myNbPnt2d = 1;
  }
  double FirstParameter() const override { return 0.0; }
  double LastParameter() const override { return 1.0; }
  bool Value(const double t, NCollection_Array1<gp_Pnt2d>& on_plane, NCollection_Array1<gp_Pnt>&) const override {
    ++asked_;
    on_plane(1) = gp_Pnt2d(jumps_ && t >= 1.0 ? t - 6.0 : t, t * t);
    return true;
  }
  bool D1(const double, NCollection_Array1<gp_Vec2d>&, NCollection_Array1<gp_Vec>&) const override { return false; }
  int asked() const { return asked_; }

 private:
  bool jumps_;
  mutable int asked_ = 0;
};

void test_fit_asks_little_more_than_its_points() {
  constexpr int kDegree = 8;
  constexpr int kPoints = 17;
  for (const bool jumps : {false, true}) {
    const Parabola curve(jumps);
    AppCont_LeastSquare fit(curve, 0.0, 1.0, AppParCurves_PassPoint, AppParCurves_PassPoint, kDegree, kPoints);
    CHECK(fit.IsDone());
    const int asked = curve.asked();
    gp_Pnt2d end;
    fit.Value().Value(1, 1.0, end);
    std::printf("  a parabola%s: %d points asked for, its end (%.9f, %.9f)\n",
                jumps ? " that jumps at its end" : "", asked, end.X(), end.Y());
    CHECK(end.Distance(gp_Pnt2d(1.0, 1.0)) <= 1e-9);
    if (!jumps) {
      // Its own 17 and the two ends, and at most six more an end.
      CHECK(asked <= kPoints + 2 + 2 * 6);
    }
  }
}

// The line (speed t, 0) over [0, 1], its very last point `jump` back.
class Line : public AppCont_Function {
 public:
  Line(double speed, double jump) : speed_(speed), jump_(jump) {
    myNbPnt = 0;
    myNbPnt2d = 1;
  }
  double FirstParameter() const override { return 0.0; }
  double LastParameter() const override { return 1.0; }
  bool Value(const double t, NCollection_Array1<gp_Pnt2d>& on_plane, NCollection_Array1<gp_Pnt>&) const override {
    ++asked_;
    on_plane(1) = gp_Pnt2d(speed_ * t - (t >= 1.0 ? jump_ : 0.0), 0.0);
    return true;
  }
  bool D1(const double, NCollection_Array1<gp_Vec2d>&, NCollection_Array1<gp_Vec>&) const override { return false; }
  int asked() const { return asked_; }

 private:
  double speed_;
  double jump_;
  mutable int asked_ = 0;
};

// The steps towards an end, at 0.05, 0.005 and so on from it, stop where the
// last two lie within 0.001 of each other and of the end's own point.
void test_fit_stops_near_the_end_s_own_point() {
  constexpr int kDegree = 8;
  constexpr int kPoints = 17;
  constexpr int kOwn = kPoints + 2;
  struct Case {
    double speed;
    double jump;
    int asked;
  };
  for (const Case& c : {
           Case{2.2, 0.0, kOwn + 4 + 4},     // the fourth step is 0.00099 long
           Case{2.3, 0.0, kOwn + 5 + 5},     // 0.00104: one more an end
           Case{1.0, 0.0009, kOwn + 4 + 4},  // the last point lies 0.0009 from where the line leads
           Case{1.0, 0.0011, kOwn + 4 + 14}, // 0.0011: all the steps there are
       }) {
    const Line line(c.speed, c.jump);
    AppCont_LeastSquare fit(line, 0.0, 1.0, AppParCurves_PassPoint, AppParCurves_PassPoint, kDegree, kPoints);
    CHECK(fit.IsDone());
    const int asked = line.asked();
    gp_Pnt2d end;
    fit.Value().Value(1, 1.0, end);
    std::printf("  a line of speed %g that jumps by %g: %d points asked for, its end at %.9f\n", c.speed, c.jump,
                asked, end.X());
    CHECK(asked == c.asked);
    // Both jumps are under the 0.1 that decides: the end's own point is taken.
    CHECK(end.Distance(gp_Pnt2d(c.speed - c.jump, 0.0)) <= 1e-9);
  }
}

} // namespace

MITCAD_PORT_TEST("7339", test_edge_over_many_spans_integrated_between_the_knots);
MITCAD_PORT_TEST("7339", test_fit_asks_little_more_than_its_points);
MITCAD_PORT_TEST("7339", test_part_of_an_edge_takes_the_points_of_a_span);
MITCAD_PORT_TEST("7339", test_limits_of_an_edge_that_are_one);
MITCAD_PORT_TEST("7339", test_crossing_of_a_knot_is_found);
MITCAD_PORT_TEST("7339", test_most_parts_an_edge_is_taken_in);
MITCAD_PORT_TEST("7339", test_fit_stops_near_the_end_s_own_point);
MITCAD_PORT_TEST("7339", test_knot_at_a_quarter_of_an_edge_is_a_limit);
