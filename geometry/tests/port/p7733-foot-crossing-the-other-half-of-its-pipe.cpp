// SPDX-License-Identifier: MIT
// Port patch 7733 (mitcad#7733, mended with mitcad#7843): a crossing of an
// edge and a face that the searches miss, and that the patch solves for, is a
// vertex of its own or none. The vertex at the edge's end is not widened to it.
//
// Two halves of a bent pipe rest a little in a plane, each ending at its own
// middle, and their ends overlap by 0.016 to 0.03 mm, as neighbouring copies
// of a wrapped mat of pipes do. The foot of one half passes through the other
// half's face in the middle of the overlap. At the overlap's ends it is 1e-5 to
// 4e-5 mm off that face, within the tolerances. With the first form of the patch
// the vertex there was widened by half the overlap, and in the union of the
// copies two short edges beside it were lost.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierSurface.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The lower part of a pipe of the radius that follows the parabola
// z = y * y / (2 * bend), from its middle x = 0 to the side, -1 or 1: one
// patch, touching the plane z = 0 in the origin.
TopoDS_Shape half_pipe(double side, double radius, double bend) {
  const double               angle = 1.2; // of the section
  const double               from = -44.0, to = 46.0;
  const double               along[3]  = {from, 0.5 * (from + to), to};
  const double               height[3] = {from * from / (2.0 * bend), from * to / (2.0 * bend), to * to / (2.0 * bend)};
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 3);
  NCollection_Array2<double> weights(1, 3, 1, 3);
  for (int j = 0; j < 3; ++j) {
    poles.SetValue(1, j + 1, gp_Pnt(0.0, along[j], height[j]));
    poles.SetValue(2, j + 1, gp_Pnt(side * radius * std::tan(0.5 * angle), along[j], height[j]));
    poles.SetValue(3, j + 1,
                   gp_Pnt(side * radius * std::sin(angle), along[j], height[j] + radius * (1.0 - std::cos(angle))));
    weights.SetValue(1, j + 1, 1.0);
    weights.SetValue(2, j + 1, std::cos(0.5 * angle));
    weights.SetValue(3, j + 1, 1.0);
  }
  const occ::handle<Geom_BSplineSurface> surface =
      GeomConvert::SurfaceToBSplineSurface(new Geom_BezierSurface(poles, weights));
  return BRepBuilderAPI_MakeFace(surface, Precision::Confusion()).Shape();
}

TopoDS_Shape moved(const TopoDS_Shape& shape, double x, double z) {
  gp_Trsf move;
  move.SetTranslation(gp_Vec(x, 0.0, z));
  return BRepBuilderAPI_Transform(shape, move, true).Shape();
}

// The halves overlap by 2 * half_overlap and rest `depth` deep in the plane.
void check_foot(double radius, double bend, double depth, double half_overlap, double fuzzy) {
  const TopoDS_Shape one   = moved(half_pipe(-1.0, radius, bend), half_overlap, -depth);
  const TopoDS_Shape other = moved(half_pipe(1.0, radius, bend), -half_overlap, -depth);

  // the foot of the one, and what is of the other above the plane
  const TopoDS_Shape  plane = BRepBuilderAPI_MakeFace(gp_Pln(gp::Origin(), gp::DZ()), -9.0, 9.0, -9.0, 9.0).Shape();
  BRepAlgoAPI_Section section(one, plane, false);
  section.Approximation(true);
  section.ComputePCurveOn1(true);
  section.ComputePCurveOn2(true);
  section.Build();
  const TopoDS_Shape below = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -80.0, -5.0), 60.0, 160.0, 5.0).Shape();
  BRepAlgoAPI_Cut    cut(other, below);
  CHECK(section.IsDone() && port::count_of(section.Shape(), TopAbs_EDGE) == 1);
  CHECK(cut.IsDone() && port::count_of(cut.Shape(), TopAbs_FACE) == 1);
  if (!section.IsDone() || !cut.IsDone()) {
    return;
  }
  TopExp_Explorer edge(section.Shape(), TopAbs_EDGE);
  TopExp_Explorer face(cut.Shape(), TopAbs_FACE);
  if (!edge.More() || !face.More()) {
    return;
  }
  const TopoDS_Shape       foot = edge.Current();
  const TopoDS_Shape       rest = face.Current();
  ShapeFix_ShapeTolerance  tolerances;
  tolerances.SetTolerance(foot, 1.6e-5, TopAbs_EDGE);
  tolerances.SetTolerance(foot, 6.0e-5, TopAbs_VERTEX);
  tolerances.SetTolerance(rest, 1.6e-5, TopAbs_FACE);

  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(foot);
  arguments.Append(rest);
  BRepAlgoAPI_BuilderAlgo split;
  split.SetArguments(arguments);
  split.SetNonDestructive(true);
  split.SetRunParallel(false);
  split.SetFuzzyValue(fuzzy);
  split.Build();
  CHECK(split.IsDone() && !split.Shape().IsNull());
  if (!split.IsDone() || split.Shape().IsNull()) {
    return;
  }
  const double widest = port::max_tolerance(split.Shape());
  std::printf("radius %.0f, bend %.0f, %.4f deep, overlap %.4f, fuzzy %.0e: widest vertex %.2e\n", radius, bend, depth,
              2.0 * half_overlap, fuzzy, widest);
  CHECK(widest <= 1.0e-3);
}

void test_foot_crossing_the_other_half_widens_no_vertex() {
  for (const double depth : {0.0040, 0.0056, 0.0075}) {
    for (const double half_overlap : {0.008, 0.0106, 0.015}) {
      check_foot(15.0, 64.0, depth, half_overlap, 1.0e-4);
      check_foot(11.0, 85.0, depth, half_overlap, 1.0e-4);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7733", test_foot_crossing_the_other_half_widens_no_vertex);
