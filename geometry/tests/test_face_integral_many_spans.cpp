// SPDX-License-Identifier: MIT
// The integrals of a B-spline face of many spans whose boundary curve has
// many pieces (mitcad#7336): its whole pieces across are evaluated at a few
// nodes of each span along, not at every boundary point. The same surface
// and boundary with fewer knots, integrated at every point, give the same
// volume, area, centres and moments. Such a face's integral is kept: the
// same face in another body, or about another point, takes no surface point
// more, and a face changed in place is measured anew. Asked to stop, the
// integral stops inside the face and keeps nothing (mitcad#7910). Counted,
// not timed.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <limits>
#include <optional>

#include <BRep_Builder.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Mat.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../analysis/src/face_integral.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

namespace test {
namespace {

using mitcad::analysis::detail::Across;
using mitcad::analysis::detail::FaceIntegrals;
using mitcad::analysis::detail::integrate_face;
using mitcad::analysis::detail::integrate_face_both;
using mitcad::analysis::detail::Integral;
using mitcad::analysis::detail::IntegralCost;

// Both ways integrate the same polynomials, exactly but for rounding.
constexpr double kSame = 1e-10;

// `spans` - 1 knots evenly between 0 and `last`, each once.
template <class Insert>
void split(int spans, double last, Insert insert) {
  NCollection_Array1<double> knots(1, spans - 1);
  NCollection_Array1<int> mults(1, spans - 1);
  for (int k = 1; k < spans; ++k) {
    knots.SetValue(k, last * k / spans);
    mults.SetValue(k, 1);
  }
  insert(knots, mults);
}

// The bicubic patch of `poles` over [0, 1] x [0, 1] with its spans split.
occ::handle<Geom_BSplineSurface> patch(const NCollection_Array2<gp_Pnt>& poles, int u_spans, int v_spans) {
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, 1.0);
  NCollection_Array1<int> mults(1, 2);
  mults.Init(4);
  const occ::handle<Geom_BSplineSurface> surface = new Geom_BSplineSurface(poles, knots, knots, mults, mults, 3, 3);
  split(u_spans, 1.0, [&](const NCollection_Array1<double>& k, const NCollection_Array1<int>& m) {
    surface->InsertUKnots(k, m, 0.0, false);
  });
  split(v_spans, 1.0, [&](const NCollection_Array1<double>& k, const NCollection_Array1<int>& m) {
    surface->InsertVKnots(k, m, 0.0, false);
  });
  return surface;
}

// A closed curve round the middle of the parameters, of four cubic arcs, in
// `spans` spans.
occ::handle<Geom2d_BSplineCurve> outline(int spans) {
  constexpr double kArc = 0.5522847498;
  constexpr double kU = 0.41;
  constexpr double kV = 0.43;
  const double x[13] = {1, 1, kArc, 0, -kArc, -1, -1, -1, -kArc, 0, kArc, 1, 1};
  const double y[13] = {0, kArc, 1, 1, 1, kArc, 0, -kArc, -1, -1, -1, -kArc, 0};
  NCollection_Array1<gp_Pnt2d> poles(1, 13);
  for (int k = 0; k < 13; ++k) {
    poles.SetValue(k + 1, gp_Pnt2d(0.5 + kU * x[k], 0.5 + kV * y[k]));
  }
  NCollection_Array1<double> knots(1, 5);
  NCollection_Array1<int> mults(1, 5);
  for (int k = 1; k <= 5; ++k) {
    knots.SetValue(k, k - 1.0);
    mults.SetValue(k, k == 1 || k == 5 ? 4 : 3);
  }
  const occ::handle<Geom2d_BSplineCurve> curve = new Geom2d_BSplineCurve(poles, knots, mults, 3);
  split(spans, 4.0, [&](const NCollection_Array1<double>& k, const NCollection_Array1<int>& m) {
    curve->InsertKnots(k, m, 0.0, false);
  });
  return curve;
}

// The surface's face inside the curve.
TopoDS_Face face_inside(const occ::handle<Geom_BSplineSurface>& surface, const occ::handle<Geom2d_BSplineCurve>& curve) {
  BRep_Builder builder;
  TopoDS_Face face;
  builder.MakeFace(face, surface, 1e-7);
  const gp_Pnt2d start = curve->Value(curve->FirstParameter());
  TopoDS_Vertex vertex;
  builder.MakeVertex(vertex, surface->Value(start.X(), start.Y()), 1e-7);
  TopoDS_Edge edge;
  builder.MakeEdge(edge);
  builder.UpdateEdge(edge, curve, face, 1e-7);
  builder.Add(edge, vertex.Oriented(TopAbs_FORWARD));
  builder.Add(edge, vertex.Oriented(TopAbs_REVERSED));
  builder.Range(edge, curve->FirstParameter(), curve->LastParameter());
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  builder.Add(wire, edge);
  builder.Add(face, wire);
  return face;
}

void check_same(const GProp_GProps& a, const GProp_GProps& b, double tolerance) {
  CHECK_NEAR_TOL(a.Mass(), b.Mass(), tolerance);
  const gp_Pnt p = a.CentreOfMass();
  const gp_Pnt q = b.CentreOfMass();
  CHECK_NEAR_TOL(p.X(), q.X(), tolerance);
  CHECK_NEAR_TOL(p.Y(), q.Y(), tolerance);
  CHECK_NEAR_TOL(p.Z(), q.Z(), tolerance);
  const gp_Mat m = a.MatrixOfInertia();
  const gp_Mat n = b.MatrixOfInertia();
  for (int i = 1; i <= 3; ++i) {
    for (int j = 1; j <= 3; ++j) {
      CHECK_NEAR_TOL(m.Value(i, j), n.Value(i, j), tolerance);
    }
  }
}

// Surface points for each boundary point: at every one, the pieces before
// it across (half of them on average) of 8 points each; at the nodes, its
// own piece and its share of the nodes.
double points_each(const IntegralCost& cost) {
  return static_cast<double>(cost.evaluations) / static_cast<double>(cost.boundary_points);
}

// A curved patch in 40 x 90 spans inside a curve of 4096 against the same
// patch in 10 x 90 inside the same curve of 1024.
void test_many_spans_measure_as_few() {
  const double height[4][4] = {{0, 2, 1, 3}, {1, 4, 2, 0}, {3, 1, 5, 2}, {0, 2, 3, 1}};
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 4);
  for (int i = 0; i < 4; ++i) {
    for (int j = 0; j < 4; ++j) {
      poles.SetValue(i + 1, j + 1, gp_Pnt(4.0 * i + 0.3 * j, 5.0 * j - 0.2 * i * i, 3.0 + height[i][j]));
    }
  }
  const TopoDS_Face many = face_inside(patch(poles, 40, 90), outline(4096));
  const TopoDS_Face few = face_inside(patch(poles, 10, 90), outline(1024));
  const gp_Pnt at(1.0, 2.0, -4.0);
  IntegralCost many_cost;
  IntegralCost few_cost;
  const std::optional<FaceIntegrals> a = integrate_face_both(many, at, &many_cost);
  const std::optional<FaceIntegrals> b = integrate_face_both(few, at, &few_cost);
  CHECK(a.has_value() && b.has_value());
  if (!a || !b) {
    return;
  }
  CHECK(many_cost.boundary_points > 4096 * 8);
  CHECK(points_each(few_cost) > 30.0);  // every point, 10 pieces across
  CHECK(points_each(many_cost) < 30.0); // 160 at every point, 40 pieces across
  CHECK(a->surface.Mass() > 50.0);
  check_same(a->volume, b->volume, kSame);
  check_same(a->surface, b->surface, kSame);
  // Each integral on its own, the same to the last bit.
  const std::optional<GProp_GProps> volume = integrate_face(many, at, Integral::Volume);
  const std::optional<GProp_GProps> surface = integrate_face(many, at, Integral::Surface);
  CHECK(volume && volume->Mass() == a->volume.Mass());
  CHECK(surface && surface->Mass() == a->surface.Mass());
}

// A face's integral is kept for the same face: about any point, reversed or
// copied, with the numbers integrating it anew gives. (Across::U, the way
// Auto goes on this face, always integrates it anew.)
void test_kept_for_the_same_face() {
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 4);
  for (int i = 0; i < 4; ++i) {
    for (int j = 0; j < 4; ++j) {
      poles.SetValue(i + 1, j + 1, gp_Pnt(3.0 * i, 4.0 * j + 0.1 * i, 2.0 + 0.7 * ((i * 2 + j * 3) % 5)));
    }
  }
  const occ::handle<Geom_BSplineSurface> surface = patch(poles, 20, 40);
  const TopoDS_Face face = face_inside(surface, outline(1024));
  const gp_Pnt beside(1.0, 2.0, -4.0);
  const gp_Pnt away(60.0, -45.0, 30.0);
  IntegralCost cost;
  // Stopped at the third question: far from the end, and nothing is kept.
  int asked = 0;
  int answers = 2;
  const mitcad::analysis::StopAsked stop = [&] { return ++asked > answers; };
  bool stopped = false;
  try {
    integrate_face_both(face, beside, nullptr, &stop);
  } catch (const mitcad::analysis::Stopped&) {
    stopped = true;
  }
  CHECK(stopped && asked == 3);
  asked = 0;
  answers = std::numeric_limits<int>::max();
  const std::optional<FaceIntegrals> first = integrate_face_both(face, beside, &cost, &stop);
  CHECK(asked > 30);
  CHECK(first.has_value());
  CHECK(cost.evaluations > 0);
  if (!first) {
    return;
  }
  // Again: no surface point, the same bits.
  const std::optional<FaceIntegrals> again = integrate_face_both(face, beside, &cost);
  CHECK(again && again->volume.Mass() == first->volume.Mass() && again->surface.Mass() == first->surface.Mass());
  CHECK(cost.evaluations == 0);
  CHECK(cost.boundary_points > 0);
  // About both points as integrated anew there.
  for (const gp_Pnt& at : {beside, away}) {
    for (const Integral integral : {Integral::Volume, Integral::Surface}) {
      const std::optional<GProp_GProps> kept = integrate_face(face, at, integral, &cost);
      CHECK(cost.evaluations == 0);
      const std::optional<GProp_GProps> anew = integrate_face(face, at, integral, &cost, Across::U);
      CHECK(cost.evaluations > 0);
      CHECK(kept && anew);
      if (kept && anew) {
        check_same(*kept, *anew, kSame);
      }
    }
  }
  // Reversed: the volume negated, the area the same.
  const TopoDS_Face reversed = TopoDS::Face(face.Reversed());
  const std::optional<FaceIntegrals> back = integrate_face_both(reversed, beside, &cost);
  CHECK(cost.evaluations == 0);
  CHECK(back && back->volume.Mass() == first->reversed_volume.Mass() && back->surface.Mass() == first->surface.Mass());
  // A copy, with a surface and curves of its own.
  const TopoDS_Face copy = face_inside(patch(poles, 20, 40), outline(1024));
  CHECK(!copy.IsSame(face));
  const std::optional<GProp_GProps> copied = integrate_face(copy, beside, Integral::Surface, &cost);
  CHECK(cost.evaluations == 0);
  CHECK(copied && copied->Mass() == first->surface.Mass());
  // Turned and shifted by its location, as a pattern's copy (mitcad#8151): no
  // surface point, and what integrating it there gives. A mirrored one is
  // integrated for itself.
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(1.0, 2.0, 3.0), gp_Dir(1.0, 2.0, -0.5)), 0.8);
  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(20.0, -5.0, 10.0));
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0.0, 1.0, 0.0), gp_Dir(1.0, 1.0, 0.0)));
  const auto there_as_anew = [&](const TopoDS_Shape& placed) {
    const TopoDS_Face there = TopoDS::Face(placed);
    const std::optional<FaceIntegrals> told = integrate_face_both(there, away, &cost);
    const std::optional<GProp_GProps> volume = integrate_face(there, away, Integral::Volume, nullptr, Across::U);
    const std::optional<GProp_GProps> area = integrate_face(there, away, Integral::Surface, nullptr, Across::U);
    CHECK(told && volume && area);
    if (told && volume && area) {
      check_same(told->volume, *volume, kSame);
      check_same(told->surface, *area, kSame);
    }
    return cost.evaluations;
  };
  const TopoDS_Shape placed = face.Moved(TopLoc_Location(turn)).Moved(TopLoc_Location(shift));
  CHECK(there_as_anew(placed) == 0);
  CHECK(there_as_anew(placed.Reversed()) == 0);
  CHECK(there_as_anew(face.Moved(TopLoc_Location(mirror))) > 0);
  // The first face changed in place: another integral, its own.
  surface->SetPole(10, 20, surface->Pole(10, 20).Translated(gp_Vec(0.0, 0.0, 2.0)));
  const std::optional<GProp_GProps> changed = integrate_face(face, beside, Integral::Surface, &cost);
  CHECK(cost.evaluations > 0);
  const std::optional<GProp_GProps> anew = integrate_face(face, beside, Integral::Surface, nullptr, Across::U);
  CHECK(changed && anew);
  if (changed && anew) {
    CHECK(changed->Mass() > first->surface.Mass() + 1e-3);
    check_same(*changed, *anew, kSame);
  }
}

// A plane patch folded back on itself inside a span along (its y is
// 10 (v - 0.47)^2): the nodes do not resolve |N| there, 20 |v - 0.47|, and
// that span is integrated at every boundary point.
void test_a_fold_inside_a_span() {
  constexpr double kFold = 0.47;
  const double y[4] = {kFold * kFold, kFold * kFold - 2.0 * kFold / 3.0, kFold * kFold - 4.0 * kFold / 3.0 + 1.0 / 3.0,
                       (1.0 - kFold) * (1.0 - kFold)};
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 4);
  for (int i = 0; i < 4; ++i) {
    for (int j = 0; j < 4; ++j) {
      poles.SetValue(i + 1, j + 1, gp_Pnt(10.0 * i / 3.0, 10.0 * y[j], 2.0));
    }
  }
  // (0.47 lies inside the span from 42/90 to 43/90.)
  IntegralCost many_cost;
  IntegralCost few_cost;
  const std::optional<GProp_GProps> many =
      integrate_face(face_inside(patch(poles, 40, 90), outline(4096)), gp_Pnt(), Integral::Surface, &many_cost);
  const std::optional<GProp_GProps> few =
      integrate_face(face_inside(patch(poles, 4, 90), outline(4096)), gp_Pnt(), Integral::Surface, &few_cost);
  CHECK(many && few);
  if (!many || !few) {
    return;
  }
  CHECK(points_each(many_cost) < 40.0);
  CHECK(few->Mass() > 10.0);
  CHECK_NEAR_TOL(many->Mass(), few->Mass(), 1e-7);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(face_integral_many_spans) {
  test::guarded("test_many_spans_measure_as_few", test::test_many_spans_measure_as_few);
  test::guarded("test_kept_for_the_same_face", test::test_kept_for_the_same_face);
  test::guarded("test_a_fold_inside_a_span", test::test_a_fold_inside_a_span);
  if (test::failures == 0) {
    std::puts("test_face_integral_many_spans: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
