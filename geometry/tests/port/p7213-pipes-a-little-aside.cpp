// SPDX-License-Identifier: MIT
// Port patch 7213 (mitcad#7213), its edge/face part: an edge that passes
// through a B-spline face at a small angle is cut there also where the
// surface bulges past the points it is searched by.
//
// The reported bodies are neighbouring copies of a woven tube segment round
// a ring, the second moved along by a little less than its length. A pipe's
// end outline and the neighbour's pipe cross on the pipe's crest at an angle
// of 0.003 rad. The step looks for the crossing in pieces of the edge that
// come near a box round some points of the surface, and the box did not hold
// the crest between them; and where it did, the search for the least
// distance stopped short of a crossing at so small an angle. The end face was
// not cut there, and Common and Cut were wrong where Fuse was right.
//
// Here two like straight pipes of radius 1, 10 mm long, the second moved 9.87
// mm along and `aside` sideways: their outlines cross at the crest and at the
// lowest line, at an angle of `aside` rad. As B-spline surfaces of degree 3
// with `spans` along the pipe and four round it, whose joints lie `turn`
// degrees from the crest.
//
// Exact: the common is 0.13 mm of the lens of two unit circles `aside` apart.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepLib.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Solid.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kLength = 10.0; // mm, a pipe
constexpr double kShared = 0.13; // mm of it in the other one

TopoDS_Shape result_of(BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& object,
                       const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.SetRunParallel(true);
  operation.Build();
  CHECK(operation.IsDone());
  return operation.IsDone() ? operation.Shape() : TopoDS_Shape();
}

struct Pipe {
  int    spans; // of the surface along the pipe
  double turn;  // degrees from the crest to the surface's joint
  double aside; // mm, how far the second pipe is moved sideways
};

TopoDS_Shape spline_pipe(int spans, double turn) {
  const double angle = turn * kPi / 180.0;
  const gp_Dir up(0.0, std::cos(angle), std::sin(angle));
  const gp_Pnt start(-0.5 * kLength, 0.0, 0.0);
  const gp_Ax3 axes(start, gp::DX(), up);
  const occ::handle<Geom_CylindricalSurface>        round = new Geom_CylindricalSurface(axes, 1.0);
  const occ::handle<Geom_RectangularTrimmedSurface> piece =
      new Geom_RectangularTrimmedSurface(round, 0.0, kLength, false);
  const occ::handle<Geom_BSplineSurface> side = GeomConvert::SurfaceToBSplineSurface(piece);
  side->IncreaseDegree(3, 3);
  for (int i = 1; i < spans; ++i) {
    side->InsertVKnot(kLength * i / spans, 1, 0.0);
  }
  BRepBuilderAPI_Sewing sewing(1.0e-6);
  sewing.Add(BRepBuilderAPI_MakeFace(side, 1.0e-7).Face());
  for (const double x : {-0.5 * kLength, 0.5 * kLength}) {
    const gp_Circ rim(gp_Ax2(gp_Pnt(x, 0.0, 0.0), gp::DX(), up), 1.0);
    BRepBuilderAPI_MakeWire outline(BRepBuilderAPI_MakeEdge(rim).Edge());
    sewing.Add(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face());
  }
  sewing.Perform();
  const TopExp_Explorer shell(sewing.SewedShape(), TopAbs_SHELL);
  CHECK(shell.More());
  if (!shell.More()) {
    return TopoDS_Shape();
  }
  TopoDS_Solid solid = BRepBuilderAPI_MakeSolid(TopoDS::Shell(shell.Current())).Solid();
  CHECK(BRepLib::OrientClosedSolid(solid));
  return solid;
}

void check_solid(const char* what, const char* order, const Pipe& of, const TopoDS_Shape& shape, double volume) {
  if (shape.IsNull()) {
    return;
  }
  const int    solids = port::count_of(shape, TopAbs_SOLID);
  const double held   = port::volume_of(shape);
  std::printf("%s%s, %d spans turned by %.0f, %.0e mm aside: %d solids, %d faces, volume %.5f of %.5f\n", what, order,
              of.spans, of.turn, of.aside, solids, port::count_of(shape, TopAbs_FACE), held, volume);
  CHECK(port::valid(shape));
  CHECK(solids == 1);
  CHECK(std::abs(held - volume) <= 1.0e-3);
}

void test_pipes_a_little_aside_are_cut_where_they_cross() {
  constexpr Pipe kPipes[] = {{12, 45.0, 1.7e-3}, {12, 45.0, 1.0e-2}, {12, 45.0, 2.0e-4},
                             {12, 30.0, 1.7e-3}, {12, 0.0, 1.7e-3},  {4, 45.0, 1.7e-3}};
  for (const Pipe& of : kPipes) {
    const TopoDS_Shape first = spline_pipe(of.spans, of.turn);
    if (first.IsNull()) {
      continue;
    }
    gp_Trsf move;
    move.SetTranslation(gp_Vec(kLength - kShared, of.aside, 0.0));
    const TopoDS_Shape second = BRepBuilderAPI_Transform(first, move, true).Shape();
    const double       lens =
        2.0 * std::acos(0.5 * of.aside) - 0.5 * of.aside * std::sqrt(4.0 - of.aside * of.aside);
    const double whole  = kPi * kLength;
    const double shared = kShared * lens;
    for (const bool reversed : {false, true}) {
      const TopoDS_Shape& object = reversed ? second : first;
      const TopoDS_Shape& tool   = reversed ? first : second;
      const char*         order  = reversed ? ", reversed" : "";
      BRepAlgoAPI_Common  common;
      BRepAlgoAPI_Cut     cut;
      BRepAlgoAPI_Fuse    fuse;
      check_solid("common", order, of, result_of(common, object, tool), shared);
      check_solid("cut", order, of, result_of(cut, object, tool), whole - shared);
      check_solid("fuse", order, of, result_of(fuse, object, tool), 2.0 * whole - shared);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7213", test_pipes_a_little_aside_are_cut_where_they_cross);
