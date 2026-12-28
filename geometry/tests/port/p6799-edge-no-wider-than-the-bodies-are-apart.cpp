// SPDX-License-Identifier: MIT
// Port patch 6799 (mitcad#6799): a curve fitted in a boolean is held between
// the points it is fitted at (a follow-up of mitcad#6396).
//
// The common of two walls at most 0.006 mm apart had an edge of 0.53 mm and
// one of 0.109 mm. Two causes, each with a body of plain numbers here (the
// OCCT lab's cases 6799-*):
//
// test_section_fit_between_its_points: the section of a strip (the offset of
// an extruded curve) and a cubic face tangent to it along the edge they share.
// The points walked lie in a cluster and one stands apart. The curve fitted
// to them measures its error at the points only, and ran 0.8 to 4.4 mm out
// and back between them. The section is no wider than 1e-4 mm.
// test_edge_whose_parameter_runs_ahead: an edge of degree 13 on a flat face.
// Beside a knot its parameter runs ahead for a hundredth of its range. The
// fit of its 2D curve did not see that, and the edge got 0.07 to 0.35 mm;
// below 0.0025 mm now, for 0.001 of its own.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <initializer_list>
#include <vector>

#include <BOPAlgo_Builder.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <IntTools_Curve.hxx>
#include <IntTools_FaceFace.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_Sequence.hxx>
#include <Precision.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

#include "port_test.hpp"

namespace {

constexpr double kStrip = 4.5;  // the strip's length
constexpr double kBeside = 4.8; // the cubic face's, on the other side of the edge
constexpr int kPoles = 7;       // of a cubic with the knots 0 1 2 3 4
constexpr double kLastKnot = 4.0;

// The average of the three knots of a pole: where a cubic linear in its
// parameter has it.
double average(int pole) {
  constexpr std::array<double, 11> flat = {0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 4.0, 4.0, 4.0};
  const auto at = static_cast<std::size_t>(pole);
  return (flat[at + 1] + flat[at + 2] + flat[at + 3]) / 3.0;
}

struct Pair {
  double width;  // of the profile z = rise y^2
  double rise;
  double offset; // the strip is the profile along x, offset by this
  double bend;   // the cubic face leaves the strip's plane by bend t^2
  double twist;  // and by twist t y
  double across; // its edge drifts from the strip's by across y in z
  double aside;  // and by aside y in x
  gp_XYZ tail;   // its edge's far end lies this far off
};

struct Faces {
  TopoDS_Face strip;
  TopoDS_Face beside;
};

Faces faces_of(const Pair& pair) {
  NCollection_Array1<double> knots(1, 5);
  NCollection_Array1<int> mults(1, 5);
  for (int k = 1; k <= 5; ++k) {
    knots(k) = k - 1.0;
    mults(k) = k == 1 || k == 5 ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> profile(1, kPoles);
  for (int i = 0; i < kPoles; ++i) {
    const double y = average(i) / kLastKnot * pair.width;
    profile(i + 1) = gp_Pnt(0.0, y, pair.rise * y * y);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(profile, knots, mults, 3);
  const occ::handle<Geom_SurfaceOfLinearExtrusion> extruded =
      new Geom_SurfaceOfLinearExtrusion(curve, gp_Dir(1.0, 0.0, 0.0));
  const occ::handle<Geom_OffsetSurface> offset = new Geom_OffsetSurface(extruded, pair.offset);
  const occ::handle<Geom_RectangularTrimmedSurface> strip =
      new Geom_RectangularTrimmedSurface(offset, 0.0, kLastKnot, 0.0, kStrip);

  // The poles of the shared edge's copy: points of the strip's edge, beside
  // each end the one its tangent there asks for, then the drift.
  std::array<gp_XYZ, kPoles> edge;
  for (int i = 0; i < kPoles; ++i) {
    edge[static_cast<std::size_t>(i)] = offset->Value(average(i), 0.0).XYZ();
  }
  const auto beside_end = [&](double end, double step) {
    const gp_XYZ p0 = offset->Value(end, 0.0).XYZ();
    const gp_XYZ p1 = offset->Value(end + step, 0.0).XYZ();
    const gp_XYZ p2 = offset->Value(end + 2.0 * step, 0.0).XYZ();
    return p0 + (p1 * 4.0 - p0 * 3.0 - p2) / 6.0e-4;
  };
  edge[1] = beside_end(0.0, 1.0e-4);
  edge[kPoles - 2] = beside_end(kLastKnot, -1.0e-4);
  edge[kPoles - 2] += pair.tail * 0.5;
  edge[kPoles - 1] += pair.tail;

  const double y0 = edge[0].Y();
  NCollection_Array2<gp_Pnt> poles(1, kPoles, 1, kPoles);
  for (int j = 0; j < kPoles; ++j) {
    gp_XYZ at = edge[static_cast<std::size_t>(j)];
    const double along = at.Y() - y0;
    at.SetZ(at.Z() + pair.across * along);
    at.SetX(at.X() + pair.aside * along);
    for (int i = 0; i < kPoles; ++i) {
      const double t = -kBeside * (1.0 - average(i) / kLastKnot);
      const double h = pair.bend * t * t + pair.twist * t * at.Y();
      poles(i + 1, j + 1) = gp_Pnt(at.X() + t, at.Y(), at.Z() + h);
    }
  }
  const occ::handle<Geom_BSplineSurface> beside = new Geom_BSplineSurface(poles, knots, knots, mults, mults, 3, 3);
  return {BRepBuilderAPI_MakeFace(strip, Precision::Confusion()).Face(),
          BRepBuilderAPI_MakeFace(beside, Precision::Confusion()).Face()};
}

void test_section_fit_between_its_points() {
  const std::vector<Pair> pairs = {
      {1.1, 0.18, -6.0, 0.09, -0.006, -1.0e-7, 0.0, gp_XYZ(0.0, 0.0, 0.0)},
      {1.1, 0.18, -6.0, 0.09, -0.003, -1.0e-7, 0.0, gp_XYZ(0.0, 0.0, 0.0)},
      {1.1, 0.18, -6.0, 0.09, -0.005, -5.0e-8, 0.0, gp_XYZ(0.0, 0.0, 0.0)},
      {1.1, 0.18, -6.0, 0.09, -0.003, -2.0e-7, 0.0, gp_XYZ(0.0, 0.0, 0.002)},
      {1.3, 0.25, -4.0, 0.06, -0.004, -1.0e-7, 1.0e-8, gp_XYZ(0.002, 0.0, 0.0)},
      {1.3, 0.25, -4.0, 0.06, -0.005, 0.0, 1.0e-8, gp_XYZ(0.001, 0.0, 0.002)},
      {1.2, 0.15, -6.0, 0.09, -0.002, -5.0e-8, 0.0, gp_XYZ(0.001, 0.0, 0.002)},
      {1.2, 0.2, -5.0, 0.08, 0.004, -1.0e-7, 1.0e-8, gp_XYZ(0.001, 0.0, -0.001)},
      {1.2, 0.2, -5.0, 0.08, 0.002, 1.0e-7, 1.0e-8, gp_XYZ(0.001, 0.0, -0.001)},
      {1.2, 0.2, -5.0, 0.08, 0.004, 3.0e-7, 1.0e-8, gp_XYZ(0.001, 0.0, 0.001)},
  };
  for (const Pair& pair : pairs) {
    const Faces faces = faces_of(pair);
    IntTools_FaceFace section;
    section.SetParameters(true, true, true, 1.0e-7);
    section.Perform(faces.strip, faces.beside);
    CHECK(section.IsDone());
    double widest = 0.0;
    const NCollection_Sequence<IntTools_Curve>& lines = section.Lines();
    for (int i = 1; i <= lines.Length(); ++i) {
      widest = std::max(widest, lines(i).Tolerance());
    }
    std::printf("section width %g rise %g twist %g: %d curves, widest %.3g\n", pair.width, pair.rise, pair.twist,
                static_cast<int>(lines.Length()), widest);
    CHECK(lines.Length() > 0);
    CHECK(widest < 1.0e-4);
  }
}

// An edge along y = 10, x from 0 to 60, of degree 13 with C1 knots, one pole
// beside the knot `middle` moved `shift` ahead.
TopoDS_Edge running_ahead(double middle, double span, double shift, int beside) {
  constexpr int kDegree = 13;
  const std::array<double, 7> values = {0.0,           0.5 * middle,         middle - span, middle,
                                        middle + span, 0.5 * (middle + 1.0), 1.0};
  const int count = static_cast<int>(values.size());
  NCollection_Array1<double> knots(1, count);
  NCollection_Array1<int> mults(1, count);
  std::vector<double> flat;
  std::size_t first = 0; // of the middle knot in the flat knots
  for (int k = 1; k <= count; ++k) {
    knots(k) = values[static_cast<std::size_t>(k - 1)];
    mults(k) = k == 1 || k == count ? kDegree + 1 : kDegree - 1;
    if (k == 4) {
      first = flat.size();
    }
    flat.insert(flat.end(), static_cast<std::size_t>(mults(k)), knots(k));
  }
  const std::size_t moved = first + static_cast<std::size_t>(beside) - 1;
  const std::size_t total = flat.size() - static_cast<std::size_t>(kDegree) - 1;
  NCollection_Array1<gp_Pnt> poles(1, static_cast<int>(total));
  for (std::size_t j = 0; j < total; ++j) {
    double sum = 0.0;
    for (std::size_t m = 1; m <= static_cast<std::size_t>(kDegree); ++m) {
      sum += flat[j + m];
    }
    poles(static_cast<int>(j) + 1) = gp_Pnt(60.0 * sum / kDegree + (j == moved ? shift : 0.0), 10.0, 0.0);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, knots, mults, kDegree);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

void test_edge_whose_parameter_runs_ahead() {
  // A flat cubic face, x 5 to 55 and y 0 to 20: the edge runs past it on
  // both sides and is split.
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 2);
  const std::array<double, 4> x = {5.0, 21.0, 38.0, 55.0};
  for (int i = 1; i <= 4; ++i) {
    poles(i, 1) = gp_Pnt(x[static_cast<std::size_t>(i - 1)], 0.0, 0.0);
    poles(i, 2) = gp_Pnt(x[static_cast<std::size_t>(i - 1)], 20.0, 0.0);
  }
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 1.0;
  NCollection_Array1<int> mults_u(1, 2);
  mults_u.Init(4);
  NCollection_Array1<int> mults_v(1, 2);
  mults_v.Init(2);
  const occ::handle<Geom_BSplineSurface> flat = new Geom_BSplineSurface(poles, knots, knots, mults_u, mults_v, 3, 1);
  for (const double middle : {0.44, 0.5}) {
    for (const double span : {0.03, 0.06}) {
      for (const double shift : {0.3, 1.2}) {
        for (const int beside : {1, 2}) {
          const TopoDS_Face face = BRepBuilderAPI_MakeFace(flat, Precision::Confusion()).Face();
          const TopoDS_Edge edge = running_ahead(middle, span, shift, beside);
          ShapeFix_ShapeTolerance tolerance;
          tolerance.SetTolerance(edge, 0.001, TopAbs_VERTEX);
          tolerance.SetTolerance(edge, 0.001, TopAbs_EDGE);
          BOPAlgo_Builder builder;
          builder.AddArgument(face);
          builder.AddArgument(edge);
          builder.SetNonDestructive(true);
          builder.SetRunParallel(false);
          builder.Perform();
          CHECK(!builder.HasErrors());
          if (builder.HasErrors()) {
            continue;
          }
          const double widest = port::max_tolerance(builder.Shape());
          std::printf("edge middle %g span %g shift %g pole %d: valid %d widest %.4f edges %d\n", middle, span, shift,
                      beside, port::valid(builder.Shape()) ? 1 : 0, widest,
                      port::count_of(builder.Shape(), TopAbs_EDGE));
          CHECK(port::valid(builder.Shape()));
          CHECK(widest < 0.0025);
        }
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("6799", test_section_fit_between_its_points);
MITCAD_PORT_TEST("6799", test_edge_whose_parameter_runs_ahead);
