// SPDX-License-Identifier: MIT
// Port patch 7213 (mitcad#7213), its walking part: a section line whose last
// step passes a border of both surfaces ends on the one it reaches first.
//
// Between the reported neighbours two strips 0.00008 mm wide cross. Their
// surfaces' ranges end 7e-7 mm apart, and the walk's last step passed both
// ends. It ended the line on the first surface's, which was the farther one:
// outside the second surface, by more than the check of a line's points
// allows (3.5e-8 in the parameter) and by less than what puts them back
// (1e-7). Straight as it is, and only some 35 steps long, the line was left
// with its two ends alone, and one of two points outside a surface leaves it
// out. With the two faces in the other order it was found.
//
// Here two like slices, some thousandths of a millimetre thick or less, of a
// ruled bar between a parabola and a straight line, facing each other, the
// second 7e-7 mm above the first. Their curved sides (the parameter along z
// runs from 0 to 1 over 10 mm) meet in two straight lines along z. The step
// comes from the faces' tolerance, so a slice of `steps` of them is 2 *
// `steps` tolerances thick; the last one of the first tolerance is thick
// enough for the line to keep points between its ends, and was right.
// test_lines_just_beside_the_limit: the same with the second slice 3.3e-7 and
// 3.7e-7 mm above the first, just inside and just outside the check's 3.5e-8.
// (Port patch 7344 has taken that check's place since; what is found is the
// same on both sides.)
//
// Exact, over the thickness: a bar holds 4/3 mm2, and the common, from
// y = x^2 to 1 - x^2, 2 sqrt(2) / 3. The slices' ends coincide within the
// tolerance.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kHeight = 10.0;   // mm, the bar
constexpr double kApart  = 7.0e-7; // mm, how much higher the second slice is, as reported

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

// Turned half round about the middle between the two outlines, and up by
// `apart`.
TopoDS_Shape facing(const TopoDS_Shape& shape, double apart) {
  gp_Trsf turn, lift;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.5, 0.0), gp::DZ()), kPi);
  lift.SetTranslation(gp_Vec(0.0, 0.0, apart));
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

// The slices of the bar with their like `apart` above them, either first.
void check_slices(const TopoDS_Shape& body, const std::vector<Slice>& slices, double apart) {
  const double whole  = 4.0 / 3.0;
  const double shared = 2.0 * std::sqrt(2.0) / 3.0;
  std::printf("%.1e mm apart\n", apart);
  for (const Slice& of : slices) {
    const TopoDS_Shape first = slice(body, of);
    if (first.IsNull()) {
      continue;
    }
    const TopoDS_Shape second = facing(first, apart);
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

void test_thin_slices_keep_the_lines_their_sides_meet_in() {
  const TopoDS_Shape body = bar();
  if (!body.IsNull()) {
    check_slices(body,
                 {{1.0e-4, 20}, {1.0e-4, 24}, {1.0e-4, 28}, {1.0e-4, 32}, {1.0e-4, 36}, {1.0e-4, 60}, {1.0e-5, 16},
                  {1.0e-5, 20}, {1.0e-5, 24}, {1.0e-5, 32}},
                 kApart);
  }
}

void test_lines_just_beside_the_limit() {
  const TopoDS_Shape body = bar();
  if (body.IsNull()) {
    return;
  }
  // 3.5e-8 of the parameter along z, which runs over kHeight.
  constexpr double kLimit = 3.5e-8 * kHeight;
  for (const double apart : {kLimit - 2.0e-8, kLimit + 2.0e-8}) {
    check_slices(body, {{1.0e-4, 24}, {1.0e-5, 20}}, apart);
  }
}

} // namespace

MITCAD_PORT_TEST("7213", test_thin_slices_keep_the_lines_their_sides_meet_in);
MITCAD_PORT_TEST("7213", test_lines_just_beside_the_limit);
