// SPDX-License-Identifier: MIT
// Port patch 7327 (mitcad#7327): in a face narrower than 2e-5 in its
// parameters a point is still told inside.
//
// Whether a point lies in a face is told by a ray from it to the face's
// edges. A ray within a fixed 1e-5 of an edge's end met that end, whatever
// the tolerance of the vertex there. In a strip 1.6e-5 wide a ray along the
// strip met an end of both long edges, and which of these counted was chance.
//
// Here two like slices, a few ten-thousandths of a millimetre thick or less,
// of a ruled bar between a parabola and a straight line, facing each other,
// the second 7e-7 mm above the first. The parameter of their curved sides runs
// from 0 to 1 over 10 mm of height, so a slice 1.6e-4 mm thick has a side
// 1.6e-5 wide; its vertices' tolerance of 1e-5 mm is 1e-6 there. The sides
// meet in two lines. The middle of one of them, 9e-6 from the side's edge, was
// taken for outside the side and the line left out; the side was then not
// divided there, and the common was one whole slice, 42 % too large, and valid.
//
// Exact, over the thickness: a slice holds 4/3 mm2, and the common, from
// y = x^2 to 1 - x^2, 2 sqrt(2) / 3. The slices' ends coincide within the
// tolerance.

#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepClass_FClassifier.hxx>
#include <BRepClass_FaceExplorer.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kHeight = 10.0;   // mm, the bar
constexpr double kApart  = 7.0e-7; // mm, how much higher the second slice is

struct Slice {
  double tolerance; // mm, of its faces, edges and vertices
  int    steps;     // how many times twice that it is thick
};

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

// The outline at a height: y = x^2 from x = -1 to 1, a spline of 100 spans,
// and the line y = 1.
TopoDS_Wire outline(double z) {
  NCollection_Array1<gp_Pnt> poles(1, 3);
  poles(1) = gp_Pnt(-1.0, 1.0, z);
  poles(2) = gp_Pnt(0.0, -1.0, z);
  poles(3) = gp_Pnt(1.0, 1.0, z);
  const occ::handle<Geom_BezierCurve>  parabola = new Geom_BezierCurve(poles);
  const occ::handle<Geom_BSplineCurve> curve    = GeomConvert::CurveToBSplineCurve(parabola);
  curve->IncreaseDegree(3);
  for (int i = 1; i < 100; ++i) {
    curve->InsertKnot(i / 100.0);
  }
  BRepBuilderAPI_MakeWire wire(BRepBuilderAPI_MakeEdge(curve).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(poles(3), poles(1)).Edge());
  CHECK(wire.IsDone());
  return wire.IsDone() ? wire.Wire() : TopoDS_Wire();
}

TopoDS_Shape bar() {
  BRepOffsetAPI_ThruSections maker(true, true);
  maker.AddWire(outline(0.0));
  maker.AddWire(outline(kHeight));
  maker.Build();
  CHECK(maker.IsDone());
  return maker.IsDone() ? maker.Shape() : TopoDS_Shape();
}

TopoDS_Shape slice(const TopoDS_Shape& whole, const Slice& of) {
  const double       thick = 2.0 * of.tolerance * of.steps;
  const TopoDS_Shape slab  = BRepPrimAPI_MakeBox(gp_Pnt(-3.0, -3.0, 0.5 * kHeight), 6.0, 6.0, thick).Shape();
  BRepAlgoAPI_Common common;
  const TopoDS_Shape cut = result_of(common, whole, slab);
  if (cut.IsNull()) {
    return cut;
  }
  const TopExp_Explorer solid(cut, TopAbs_SOLID);
  CHECK(solid.More());
  if (!solid.More()) {
    return TopoDS_Shape();
  }
  ShapeFix_ShapeTolerance().SetTolerance(solid.Current(), of.tolerance);
  return solid.Current();
}

// Turned half round about the middle between the two outlines, and up.
TopoDS_Shape facing(const TopoDS_Shape& shape) {
  gp_Trsf turn, lift;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.5, 0.0), gp::DZ()), kPi);
  lift.SetTranslation(gp_Vec(0.0, 0.0, kApart));
  return BRepBuilderAPI_Transform(shape, lift * turn, true).Shape();
}

void check_solids(const char* what, const char* order, const Slice& of, const TopoDS_Shape& shape, int expected,
                  double area) {
  if (shape.IsNull()) {
    return;
  }
  const double thick  = 2.0 * of.tolerance * of.steps;
  const int    solids = port::count_of(shape, TopAbs_SOLID);
  const double share  = port::volume_of(shape) / (area * thick);
  std::printf("%s%s, %.1e mm thick within %.0e: %d solids, %d faces, %.5f of the exact volume\n", what, order, thick,
              of.tolerance, solids, port::count_of(shape, TopAbs_FACE), share);
  CHECK(port::valid(shape));
  CHECK(solids == expected);
  CHECK(std::abs(share - 1.0) <= 5.0e-3);
}

// The slices' thicknesses in their tolerances, 2 * steps: from 4, where the
// ends' vertices do not yet touch, to 24, which was right before too.
constexpr Slice kSlices[] = {{1.0e-5, 2}, {1.0e-5, 5}, {1.0e-5, 8}, {1.0e-5, 10}, {1.0e-5, 12}, {1.0e-6, 8}};

void test_points_inside_a_thin_side_are_inside() {
  const TopoDS_Shape body = bar();
  if (body.IsNull()) {
    return;
  }
  for (const Slice& of : kSlices) {
    // The side's parameters: u from 0 to 1, v from 0.5 up by this.
    const double width = 2.0 * of.tolerance * of.steps / kHeight;
    int          sides = 0, inside = 0, outside = 0;
    for (TopExp_Explorer faces(slice(body, of), TopAbs_FACE); faces.More(); faces.Next()) {
      const TopoDS_Face& face = TopoDS::Face(faces.Current());
      if (BRepAdaptor_Surface(face).GetType() != GeomAbs_BSplineSurface) {
        continue;
      }
      ++sides;
      BRepClass_FaceExplorer explorer(face);
      BRepClass_FClassifier  classifier;
      for (int i = 1; i < 20; ++i) {
        const double u = i / 20.0;
        for (const double across : {0.3, 0.43, 0.5, 0.57, 0.7}) {
          classifier.Perform(explorer, gp_Pnt2d(u, 0.5 + width * across), 1.0e-9);
          inside += classifier.State() == TopAbs_IN ? 1 : 0;
        }
        for (const double across : {-0.5, 1.5}) {
          classifier.Perform(explorer, gp_Pnt2d(u, 0.5 + width * across), 1.0e-9);
          outside += classifier.State() == TopAbs_OUT ? 1 : 0;
        }
      }
    }
    std::printf("%.1e mm thick within %.0e: %d of 95 points inside, %d of 38 outside\n",
                2.0 * of.tolerance * of.steps, of.tolerance, inside, outside);
    CHECK(sides == 1);
    CHECK(inside == 95);
    CHECK(outside == 38);
  }
}

void test_two_slices_a_few_tolerances_thick() {
  const double       whole  = 4.0 / 3.0;
  const double       shared = 2.0 * std::sqrt(2.0) / 3.0;
  const TopoDS_Shape body   = bar();
  if (body.IsNull()) {
    return;
  }
  for (const Slice& of : kSlices) {
    const TopoDS_Shape first = slice(body, of);
    if (first.IsNull()) {
      continue;
    }
    const TopoDS_Shape second = facing(first);
    for (const bool reversed : {false, true}) {
      const TopoDS_Shape& object = reversed ? second : first;
      const TopoDS_Shape& tool   = reversed ? first : second;
      const char*         order  = reversed ? ", reversed" : "";
      BRepAlgoAPI_Common  common;
      BRepAlgoAPI_Cut     cut;
      BRepAlgoAPI_Fuse    fuse;
      check_solids("common", order, of, result_of(common, object, tool), 1, shared);
      check_solids("cut", order, of, result_of(cut, object, tool), 2, whole - shared);
      check_solids("fuse", order, of, result_of(fuse, object, tool), 1, 2.0 * whole - shared);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7327", test_points_inside_a_thin_side_are_inside);
MITCAD_PORT_TEST("7327", test_two_slices_a_few_tolerances_thick);
