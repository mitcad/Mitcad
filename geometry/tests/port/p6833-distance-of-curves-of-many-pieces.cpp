// SPDX-License-Identifier: MIT
// Port patch 6833 (mitcad#6833): the distance of two curves of many pieces
// that run at one distance.
//
// OCCT's general search takes each pair of the two curves' smooth pieces in
// turn and keeps what it has found from pair to pair. Where the curves run
// at one distance it finds very many points, and after every pair it went
// through all of them again, twice: a time that grows with the cube of the
// pieces, and a file with such a pair of edges on a face did not come to
// open. The test builds two arcs a hair apart as splines of quadratic pieces
// that meet at double knots, and as polylines, with OCCT alone, and asks for
// their distances: with 240 pieces each, some 4e9 inspections of a point
// found before without the patch and 2e5 with it, so that without it the
// test does not end within its time limit. Curves nearest at one place keep
// their distance.

#include <cmath>
#include <cstdio>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRadius = 32.34579;
constexpr double kGap = 1.8e-4;

// The arc about (x, 0, 0), axis Z, as `pieces` quadratic arcs that meet at
// double knots: the circle exactly.
TopoDS_Edge arc_in_pieces(double x, double radius, double from, double to, int pieces) {
  NCollection_Array1<gp_Pnt> poles(1, 2 * pieces + 1);
  NCollection_Array1<double> weights(1, 2 * pieces + 1);
  NCollection_Array1<double> knots(1, pieces + 1);
  NCollection_Array1<int> multiplicities(1, pieces + 1);
  const double half = (to - from) / (2.0 * pieces);
  for (int i = 0; i <= 2 * pieces; ++i) {
    const double weight = i % 2 == 0 ? 1.0 : std::cos(half);
    const double angle = from + half * i;
    poles(i + 1) = gp_Pnt(x + radius / weight * std::cos(angle), radius / weight * std::sin(angle), 0.0);
    weights(i + 1) = weight;
  }
  for (int i = 0; i <= pieces; ++i) {
    knots(i + 1) = i;
    multiplicities(i + 1) = i == 0 || i == pieces ? 3 : 2;
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, weights, knots, multiplicities, 2);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

// The same arc about the origin as a polyline (degree 1).
TopoDS_Edge polyline(double radius, double from, double to, int pieces) {
  NCollection_Array1<gp_Pnt> poles(1, pieces + 1);
  NCollection_Array1<double> knots(1, pieces + 1);
  NCollection_Array1<int> multiplicities(1, pieces + 1);
  for (int i = 0; i <= pieces; ++i) {
    const double angle = from + (to - from) * i / pieces;
    poles(i + 1) = gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), 0.0);
    knots(i + 1) = i;
    multiplicities(i + 1) = i == 0 || i == pieces ? 2 : 1;
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, knots, multiplicities, 1);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

// The distance, -1 where the extrema raises or does not finish.
double distance(const TopoDS_Shape& a, const TopoDS_Shape& b, const char* what) {
  try {
    OCC_CATCH_SIGNALS
    const BRepExtrema_DistShapeShape measured(a, b);
    if (measured.IsDone() && measured.NbSolution() > 0) {
      std::fprintf(stderr, "%s: %.9f\n", what, measured.Value());
      return measured.Value();
    }
    std::fprintf(stderr, "%s: no distance\n", what);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: raised '%s'\n", what, failure.what());
  }
  return -1.0;
}

void test_arcs_of_many_pieces_at_one_distance() {
  constexpr int kPieces = 240;
  const TopoDS_Edge outer = arc_in_pieces(0.0, kRadius, 0.3, 5.9, kPieces);
  const TopoDS_Edge inner = arc_in_pieces(0.0, kRadius - kGap, 0.37, 5.8, kPieces);
  CHECK(std::abs(distance(outer, inner, "the outer arc and the inner one") - kGap) < 1e-7);
}

void test_polylines_of_many_pieces_at_one_distance() {
  constexpr int kPieces = 240;
  // The segments lie parallel, nearer by the cosine of half their angle.
  const double apart = kGap * std::cos(5.6 / (2.0 * kPieces));
  const TopoDS_Edge outer = polyline(kRadius, 0.3, 5.9, kPieces);
  const TopoDS_Edge inner = polyline(kRadius - kGap, 0.3, 5.9, kPieces);
  CHECK(std::abs(distance(outer, inner, "the outer polyline and the inner one") - apart) < 1e-7);
}

void test_arcs_nearest_at_one_place_keep_their_distance() {
  // 0.1 mm smaller and 0.05 mm off the centre: 0.05 mm apart on the far side.
  const TopoDS_Edge outer = arc_in_pieces(0.0, kRadius, 0.3, 5.9, 40);
  const TopoDS_Edge inner = arc_in_pieces(-0.05, kRadius - 0.1, 0.37, 5.8, 40);
  CHECK(std::abs(distance(outer, inner, "arcs nearest at one place") - 0.05) < 1e-6);
}

} // namespace

MITCAD_PORT_TEST("6833", test_arcs_of_many_pieces_at_one_distance);
MITCAD_PORT_TEST("6833", test_polylines_of_many_pieces_at_one_distance);
MITCAD_PORT_TEST("6833", test_arcs_nearest_at_one_place_keep_their_distance);
