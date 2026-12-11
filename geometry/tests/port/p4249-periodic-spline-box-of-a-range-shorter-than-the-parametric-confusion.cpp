// SPDX-License-Identifier: MIT
// Port patch 4249 (mitcad#4249, the stress corpus of mitcad#2968): the box
// of a periodic B-spline curve over a range narrower than
// Precision::PConfusion() was the whole curve's (ElCLib::AdjustPeriodic
// took such a range as a whole turn). The edge intersection narrows two
// edges' ranges in turn to the boxes of each other's: a periodic spline
// outline crossed at a right angle by a line narrowed to the crossing at
// once, its box stayed the whole outline's, the line's range stayed from its
// start to 96 mm along it, and the crossing 75 mm along the line was put on
// the line's start vertex, grown by 75 mm to cover it.
//
// The outline: a closed periodic cubic B-spline of 8 poles, 2450 mm across,
// its top near y = 720 at x = 0; extruded 1000 up. A box notch
// 150 x 150 x 500 with its centre on the outline at the top
// (x -75..75, y 645..795, z 500..1000), its top flush with the body's.
// - The box of the outline over a range of 6e-10 at its crossing with
//   x = -75: within 1e-3 of the crossing (before: the whole outline's,
//   2450 x 1640).
// - The line along the notch's top edge at x = -75 against the outline at
//   z = 1000: one crossing vertex at (-75, 720.158, 1000), tolerance under
//   1e-4 (before: the line's start (-75, 645, 1000) with 75.158).
// - The notch cut from the extrusion (BRepAlgoAPI_Cut, exact): valid, 7
//   faces (the side, the bottom, the top with 5 edges and the notch's 4),
//   largest vertex and edge tolerance under 1e-4 (before: 150.158, the
//   notch's four top corners one vertex, the top face with 2 edges).

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <BndLib_Add3dCurve.hxx>
#include <Bnd_Box.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The crossing of the outline with x = -75 near its top (y = 720.158).
constexpr double kCrossingY = 720.15812332294;

// The closed periodic outline in the plane z.
occ::handle<Geom_BSplineCurve> outline(double z) {
  const double xy[8][2] = {{1329.42857143, -60.0},          {1031.14285714, 747.428571429},
                           {0.0, 706.285714286},            {-1031.14285714, 747.428571429},
                           {-1329.42857143, -60.0},         {-851.142857143, -507.428571429},
                           {0.0, -1066.28571429},           {851.142857143, -507.428571429}};
  NCollection_Array1<gp_Pnt> poles(1, 8);
  for (int i = 0; i < 8; ++i) {
    poles.SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], z));
  }
  NCollection_Array1<double> knots(1, 9);
  NCollection_Array1<int>    mults(1, 9);
  for (int i = 1; i <= 9; ++i) {
    knots.SetValue(i, i - 1.0);
    mults.SetValue(i, 1);
  }
  return new Geom_BSplineCurve(poles, knots, mults, 3, true);
}

// The outline extruded 1000 up.
TopoDS_Shape extrusion() {
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(outline(0.0));
  const TopoDS_Wire wire = BRepBuilderAPI_MakeWire(edge);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire, true);
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1000.0)).Shape();
}

// The outline's parameter where it crosses x = -75 near its top.
double crossing_parameter(const occ::handle<Geom_BSplineCurve>& curve) {
  // The step of 0.01 over the period where x passes -75 with y above 600,
  // then bisection in it.
  const auto side = [&](double t) { return curve->Value(t).X() + 75.0; };
  double lo = -1.0;
  for (int i = 0; i < 800 && lo < 0.0; ++i) {
    const double t = 0.01 * i;
    if (curve->Value(t).Y() > 600.0 && side(t) * side(t + 0.01) <= 0.0) {
      lo = t;
    }
  }
  CHECK(lo >= 0.0);
  double hi = lo + 0.01;
  const bool rising = side(lo) < 0.0;
  for (int i = 0; i < 200; ++i) {
    const double mid = 0.5 * (lo + hi);
    if ((side(mid) < 0.0) == rising) {
      lo = mid;
    } else {
      hi = mid;
    }
  }
  return 0.5 * (lo + hi);
}

void test_box_of_a_short_range() {
  const occ::handle<Geom_BSplineCurve> curve = outline(0.0);
  const double                         t     = crossing_parameter(curve);
  CHECK(std::abs(curve->Value(t).Y() - kCrossingY) < 1e-6);
  Bnd_Box box;
  BndLib_Add3dCurve::Add(GeomAdaptor_Curve(curve), t - 3e-10, t + 3e-10, 0.0, box);
  CHECK(!box.IsVoid());
  if (box.IsVoid()) {
    return;
  }
  const double diagonal = std::sqrt(box.SquareExtent());
  std::printf("the box of a range of 6e-10: diagonal %.3g mm\n", diagonal);
  CHECK(diagonal < 1e-3);
  CHECK(!box.IsOut(gp_Pnt(-75.0, kCrossingY, 0.0)));
}

void test_line_across_the_outline() {
  const TopoDS_Edge line = BRepBuilderAPI_MakeEdge(gp_Pnt(-75.0, 645.0, 1000.0), gp_Pnt(-75.0, 795.0, 1000.0));
  const TopoDS_Edge top  = BRepBuilderAPI_MakeEdge(outline(1000.0));
  BRepAlgoAPI_Section section(line, top);
  CHECK(section.IsDone() && !section.HasErrors());
  if (!section.IsDone()) {
    return;
  }
  int vertices = 0;
  for (TopExp_Explorer v(section.Shape(), TopAbs_VERTEX); v.More(); v.Next()) {
    ++vertices;
    const TopoDS_Vertex& vertex = TopoDS::Vertex(v.Current());
    const gp_Pnt         at     = BRep_Tool::Pnt(vertex);
    std::printf("crossing at (%.6f, %.6f, %.6f), tolerance %.3g\n", at.X(), at.Y(), at.Z(),
                BRep_Tool::Tolerance(vertex));
    CHECK(at.Distance(gp_Pnt(-75.0, kCrossingY, 1000.0)) < 1e-4);
    CHECK(BRep_Tool::Tolerance(vertex) < 1e-4);
  }
  CHECK(vertices == 1);
}

void test_notch_flush_with_the_top() {
  const TopoDS_Shape body  = extrusion();
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-75.0, 645.0, 500.0), 150.0, 150.0, 500.0).Shape();
  BRepAlgoAPI_Cut    cut(body, notch);
  CHECK(cut.IsDone() && !cut.HasErrors());
  if (!cut.IsDone()) {
    return;
  }
  const TopoDS_Shape& result = cut.Shape();
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == 7);
  const double tolerance = port::max_tolerance(result);
  std::printf("the notch flush with the top: %d faces, largest tolerance %.3g\n",
              port::count_of(result, TopAbs_FACE), tolerance);
  CHECK(tolerance < 1e-4);
  // The top (z = 1000) with 5 edges, and the notch's 4 faces within its box.
  int tops = 0;
  int notch_faces = 0;
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(f.Current(), box, false, false);
    double xlo = 0.0, ylo = 0.0, zlo = 0.0, xhi = 0.0, yhi = 0.0, zhi = 0.0;
    box.Get(xlo, ylo, zlo, xhi, yhi, zhi);
    (void)zhi;
    if (zlo > 1000.0 - 1e-3) {
      ++tops;
      CHECK(port::count_of(f.Current(), TopAbs_EDGE) == 5);
    }
    if (xlo > -75.0 - 1e-3 && xhi < 75.0 + 1e-3 && ylo > 645.0 - 1e-3 && yhi < 795.0 + 1e-3 && zlo > 500.0 - 1e-3) {
      ++notch_faces;
    }
  }
  CHECK(tops == 1);
  CHECK(notch_faces == 4);
}

} // namespace

MITCAD_PORT_TEST("4249", test_box_of_a_short_range);
MITCAD_PORT_TEST("4249", test_line_across_the_outline);
MITCAD_PORT_TEST("4249", test_notch_flush_with_the_top);
