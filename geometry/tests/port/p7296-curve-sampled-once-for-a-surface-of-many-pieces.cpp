// SPDX-License-Identifier: MIT
// Port patch 7296: a curve intersected with a surface of many pieces is
// sampled once, not once for every piece.
// IntCurveSurface_HInter takes a surface apart where it is not C2 (the
// offset of a cubic B-spline surface with simple knots: at every knot) and
// intersects the curve with one piece after another. For each piece it made
// the curve's polygons anew, though they do not depend on the surface: the
// shell of a loft whose sides have some thousand pieces each spent nine
// tenths of its time there.
//
// The curve counts how often its B-spline is asked for, which the sampling
// does once for each of the curve's own C2 intervals: with the patch as often
// on a surface of 400 pieces as on one of a single piece, without it 400
// times as often. The intersections are those of the surface: on it, at the
// curve's parameters, and as many as the curve crosses it.

#include <cmath>
#include <cstdio>

#include <GeomAPI_Interpolate.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_OffsetSurface.hxx>
#include <IntCurveSurface_HInter.hxx>
#include <IntCurveSurface_IntersectionPoint.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_HArray1.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// A curve that counts how often it is sampled.
class CountingCurve : public GeomAdaptor_Curve {
public:
  explicit CountingCurve(const occ::handle<Geom_BSplineCurve>& curve) : GeomAdaptor_Curve(curve) {}

  occ::handle<Geom_BSplineCurve> BSpline() const override {
    ++m_asked;
    return GeomAdaptor_Curve::BSpline();
  }

  int asked() const { return m_asked; }

private:
  mutable int m_asked = 0;
};

// A cubic B-spline surface of `spans` by `spans` spans over the square of
// 100, waving a little, and its offset by 2: the offset's height at a point
// is between 1 and 3.
occ::handle<Geom_OffsetSurface> offset_surface(int spans) {
  const int count = spans + 3;
  NCollection_Array2<gp_Pnt> poles(1, count, 1, count);
  for (int i = 1; i <= count; ++i) {
    for (int j = 1; j <= count; ++j) {
      const double x = 100.0 * (i - 1) / (count - 1);
      const double y = 100.0 * (j - 1) / (count - 1);
      poles(i, j) = gp_Pnt(x, y, 0.5 * std::sin(x / 15.0) * std::cos(y / 20.0));
    }
  }
  NCollection_Array1<double> knots(1, spans + 1);
  NCollection_Array1<int> multiplicities(1, spans + 1);
  for (int i = 1; i <= spans + 1; ++i) {
    knots(i) = i - 1;
    multiplicities(i) = i == 1 || i == spans + 1 ? 4 : 1;
  }
  const occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(poles, knots, knots, multiplicities, multiplicities, 3, 3);
  return new Geom_OffsetSurface(surface, 2.0);
}

// A curve through ten points above and below the offset in turn: it crosses
// it nine times.
occ::handle<Geom_BSplineCurve> crossing_curve() {
  const int count = 10;
  const occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, count);
  for (int i = 1; i <= count; ++i) {
    points->SetValue(i, gp_Pnt(3.0 + 9.4 * i, 20.0 + 6.1 * i, i % 2 == 0 ? 12.0 : -8.0));
  }
  GeomAPI_Interpolate interpolate(points, false, 1e-7);
  interpolate.Perform();
  return interpolate.IsDone() ? interpolate.Curve() : occ::handle<Geom_BSplineCurve>();
}

// How often the curve is asked for its B-spline in its intersection with the
// surface, with and without kept polyhedra; the intersections checked.
int asked_on(int spans, const occ::handle<Geom_BSplineCurve>& curve, bool kept_polyhedra) {
  const occ::handle<Geom_OffsetSurface> surface = offset_surface(spans);
  const occ::handle<GeomAdaptor_Surface> adaptor = new GeomAdaptor_Surface(surface);
  CHECK(adaptor->NbUIntervals(GeomAbs_C2) == spans);
  CHECK(adaptor->NbVIntervals(GeomAbs_C2) == spans);
  const occ::handle<CountingCurve> counting = new CountingCurve(curve);
  IntCurveSurface_HInter intersection;
  if (kept_polyhedra) {
    IntCurveSurface_HInter::Polyhedra polyhedra;
    intersection.Perform(counting, adaptor, polyhedra);
  } else {
    intersection.Perform(counting, adaptor);
  }
  CHECK(intersection.IsDone());
  if (!intersection.IsDone()) {
    return -1;
  }
  std::printf("%d x %d pieces, polyhedra %s: sampled %d times, %d intersections\n", spans, spans,
              kept_polyhedra ? "kept" : "made", counting->asked(), intersection.NbPoints());
  // (One more where a crossing lies on two pieces' common side.)
  CHECK(intersection.NbPoints() >= 9);
  for (int i = 1; i <= intersection.NbPoints(); ++i) {
    const IntCurveSurface_IntersectionPoint& point = intersection.Point(i);
    CHECK(curve->Value(point.W()).Distance(point.Pnt()) < 1e-6);
    CHECK(surface->Value(point.U(), point.V()).Distance(point.Pnt()) < 1e-6);
  }
  return counting->asked();
}

void test_curve_sampled_once_for_all_pieces() {
  const occ::handle<Geom_BSplineCurve> curve = crossing_curve();
  CHECK(!curve.IsNull());
  if (curve.IsNull()) {
    return;
  }
  for (const bool kept_polyhedra : {false, true}) {
    const int on_one = asked_on(1, curve, kept_polyhedra);
    const int on_many = asked_on(20, curve, kept_polyhedra);
    CHECK(on_one > 0);
    CHECK(on_many == on_one);
  }
}

} // namespace

MITCAD_PORT_TEST("7296", test_curve_sampled_once_for_all_pieces);
