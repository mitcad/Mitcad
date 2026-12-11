// SPDX-License-Identifier: MIT
// A box notch flush with the top of an extruded spline (mitcad#4249, the
// stress corpus of mitcad#2968, OCCT port patch 4249).
//
// The outline: a closed periodic cubic B-spline of 8 poles, 2450 mm across,
// extruded 1000 up; the notch 150 x 150 x 500 with its centre on the outline
// at the top (x -75..75, y 645..795, z 500..1000), its top flush with the
// body's. The kernel's exact cut merged the notch's four top corners into
// one vertex of 150 mm tolerance (the box of the outline over the crossing's
// tiny range was the whole outline's, port patch 4249); the result passed
// the checker, and the shell of it did not close up.
// - MitCad's Cut of the notch: one piece, valid, 7 faces (the side, the
//   bottom, the top with 5 edges and the notch's 4), the largest vertex
//   tolerance under 1e-4.
// - detail::stretched_vertex: a box 10 x 10 x 10 with a vertex of
//   tolerance 5 (half its edge) is out of all proportion to the box as it
//   was; with 1e-3 it is not, nor where the operand itself had 1 already,
//   nor for a fuzzy value of 1.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/invalid_result.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The outline extruded 1000 up, its faces named N1, N2, ...
ShapePtr extrusion() {
  const double xy[8][2] = {{1329.42857143, -60.0},  {1031.14285714, 747.428571429},  {0.0, 706.285714286},
                           {-1031.14285714, 747.428571429}, {-1329.42857143, -60.0}, {-851.142857143, -507.428571429},
                           {0.0, -1066.28571429}, {851.142857143, -507.428571429}};
  NCollection_Array1<gp_Pnt> poles(1, 8);
  for (int i = 0; i < 8; ++i) {
    poles.SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
  }
  NCollection_Array1<double> knots(1, 9);
  NCollection_Array1<int> mults(1, 9);
  for (int i = 1; i <= 9; ++i) {
    knots.SetValue(i, i - 1.0);
    mults.SetValue(i, 1);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, knots, mults, 3, true);
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(curve);
  const TopoDS_Wire wire = BRepBuilderAPI_MakeWire(edge);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire, true);
  const TopoDS_Shape body = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1000.0)).Shape();
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

ShapePtr box(const gp_Pnt& corner, double dx, double dy, double dz, const char* prefix) {
  const TopoDS_Shape solid = BRepPrimAPI_MakeBox(corner, dx, dy, dz).Shape();
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {prefix + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(solid, faces);
}

double largest_vertex_tolerance(const TopoDS_Shape& shape) {
  double largest = 0.0;
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    largest = std::max(largest, BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
  }
  return largest;
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

void test_cut_of_the_notch() {
  const ShapePtr body = extrusion();
  const ShapePtr notch = box(gp_Pnt(-75.0, 645.0, 500.0), 150.0, 150.0, 500.0, "T");
  const BooleanResult result = boolean(BooleanOp::Cut, {body.get()}, *notch);
  CHECK(result.pieces.size() == 1);
  if (result.pieces.size() != 1) {
    return;
  }
  const TopoDS_Shape& cut = result.pieces.front().shape->occt();
  CHECK(BRepCheck_Analyzer(cut).IsValid());
  CHECK(count_of(cut, TopAbs_SOLID) == 1);
  const double tolerance = largest_vertex_tolerance(cut);
  std::printf("the notch cut: %d faces, largest vertex tolerance %.3g\n", result.pieces.front().shape->face_count(),
              tolerance);
  CHECK(result.pieces.front().shape->face_count() == 7);
  CHECK(tolerance < 1e-4);
  int tops = 0;
  int notch_faces = 0;
  for (TopExp_Explorer f(cut, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box bounds;
    BRepBndLib::AddOptimal(f.Current(), bounds, false, false);
    double xlo = 0.0, ylo = 0.0, zlo = 0.0, xhi = 0.0, yhi = 0.0, zhi = 0.0;
    bounds.Get(xlo, ylo, zlo, xhi, yhi, zhi);
    (void)zhi;
    if (zlo > 1000.0 - 1e-3) {
      ++tops;
      CHECK(count_of(f.Current(), TopAbs_EDGE) == 5);
    }
    if (xlo > -75.0 - 1e-3 && xhi < 75.0 + 1e-3 && ylo > 645.0 - 1e-3 && yhi < 795.0 + 1e-3 && zlo > 500.0 - 1e-3) {
      ++notch_faces;
    }
  }
  CHECK(tops == 1);
  CHECK(notch_faces == 4);
}

// A copy of a box 10 x 10 x 10 with its first vertex's tolerance raised to
// `tolerance`.
TopoDS_Shape box_with_vertex_tolerance(const TopoDS_Shape& box, double tolerance) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(box).Shape();
  TopExp_Explorer v(copy, TopAbs_VERTEX);
  BRep_Builder().UpdateVertex(TopoDS::Vertex(v.Current()), tolerance);
  return copy;
}

void test_stretched_vertex() {
  const TopoDS_Shape cube = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 10.0, 10.0, 10.0).Shape();
  // A tenth of the cube's diagonal (17.3) is 1.73.
  CHECK(detail::stretched_vertex(box_with_vertex_tolerance(cube, 5.0), {cube}) > 4.9);
  CHECK(detail::stretched_vertex(box_with_vertex_tolerance(cube, 1e-3), {cube}) == 0.0);
  CHECK(detail::stretched_vertex(cube, {cube}) == 0.0);
  // The operand already had a vertex of tolerance 1: ten times that is 10.
  const TopoDS_Shape loose = box_with_vertex_tolerance(cube, 1.0);
  CHECK(detail::stretched_vertex(box_with_vertex_tolerance(cube, 5.0), {loose}) == 0.0);
  // A fuzzy value of 1 widens tolerances on purpose: ten times it is 10.
  CHECK(detail::stretched_vertex(box_with_vertex_tolerance(cube, 5.0), {cube}, 1.0) == 0.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(notch_flush_with_spline_top) {
  test::guarded("test_cut_of_the_notch", test::test_cut_of_the_notch);
  test::guarded("test_stretched_vertex", test::test_stretched_vertex);
  if (test::failures == 0) {
    std::puts("test_notch_flush_with_spline_top: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
