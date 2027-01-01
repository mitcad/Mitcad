// SPDX-License-Identifier: MIT
// Port patch 7959: a disc's rim dressed on past a boss, and over a notch or a
// groove, with flat sides (mitcad#7959).
//
// A disc of radius 20, 12 high, about (0, -20), on a plate 3 high. A boss, a
// notch or a groove with flat sides reaches 1 into the disc, and the rim is one
// edge from one side of it round to the other. Rounded and chamfered by 1.5 the
// solid was not valid (but the notch of three sides rounded, geometry.port.7892).
// A square one's walls cut the blend past the sections at which the rim ends; a
// groove's sides, along the disc's radii, cut it along those sections. Over 100
// and 150 degrees the blend's guide has to run on round the rim. 30 degrees lies
// below the limit (35.8) under which it runs on straight, 40 above it.
//
// The groove with the disc's side in two faces, the rim in two edges or three.
//
// The other geometry: the mouth of a bore of radius 20 with a keyway, and with a
// groove of 60 degrees, where the contact on the face lies outside the rim.
//
// Each result is one valid solid with the volume of the whole rim dressed first
// and the boss joined, or the notch cut, after it.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <NCollection_List.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// `body` with `tool` joined, or cut out; its faces and edges merged if asked.
TopoDS_Shape combined(const TopoDS_Shape& body, const TopoDS_Shape& tool, bool cut, bool merge) {
  BRepAlgoAPI_Fuse               fuse;
  BRepAlgoAPI_Cut                taken;
  BRepAlgoAPI_BooleanOperation&  operation = cut ? static_cast<BRepAlgoAPI_BooleanOperation&>(taken) : fuse;
  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(body);
  tools.Append(tool);
  operation.SetArguments(arguments);
  operation.SetTools(tools);
  operation.Build();
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  if (merge) {
    operation.SimplifyResult(true, true);
  }
  return operation.Shape();
}

// The point at the radius r from the disc's axis, `degrees` from the y axis.
gp_Pnt polar(double r, double degrees) {
  const double a = degrees * std::acos(-1.0) / 180.0;
  return gp_Pnt(r * std::sin(a), -20.0 + r * std::cos(a), 0.0);
}

TopoDS_Edge arc(double r, double from, double to) {
  return BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(polar(r, from), polar(r, 0.5 * (from + to)), polar(r, to)).Value())
    .Edge();
}

TopoDS_Shape prism(const TopoDS_Wire& outline, double height) {
  BRepBuilderAPI_MakeFace bottom(outline, true);
  CHECK(bottom.IsDone());
  return bottom.IsDone() ? BRepPrimAPI_MakePrism(bottom.Face(), gp_Vec(0, 0, height)).Shape() : TopoDS_Shape();
}

// Of four flat sides, 10 wide at y `back` and `front` wide at y `at`.
TopoDS_Shape block(double front, double at, double back) {
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(-0.5 * front, at, 0), gp_Pnt(0.5 * front, at, 0), gp_Pnt(5, back, 0),
                                     gp_Pnt(-5, back, 0), true);
  return prism(outline.Wire(), 20.0);
}

// A sector of a ring about the disc's axis, its sides along the radii.
TopoDS_Shape groove(double inner, double outer, double degrees) {
  const double            h = 0.5 * degrees;
  BRepBuilderAPI_MakeWire outline;
  outline.Add(arc(inner, -h, h));
  outline.Add(BRepBuilderAPI_MakeEdge(polar(inner, h), polar(outer, h)).Edge());
  outline.Add(arc(outer, h, -h));
  outline.Add(BRepBuilderAPI_MakeEdge(polar(outer, -h), polar(inner, -h)).Edge());
  CHECK(outline.IsDone());
  return prism(outline.Wire(), 20.0);
}

TopoDS_Shape plate(double height) {
  return BRepPrimAPI_MakeBox(gp_Pnt(-25, -45, 0), gp_Pnt(25, 25, height)).Shape();
}

TopoDS_Shape cylinder() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, -20, 0), gp_Dir(0, 0, 1), gp_Dir(0, 1, 0)), 20.0, 12.0).Shape();
}

std::vector<TopoDS_Edge> rim_of(const TopoDS_Shape& body) {
  std::vector<TopoDS_Edge> rim;
  for (const TopoDS_Edge& edge :
       port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z() - 12.0) < 1e-6; })) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - 20.0) < 1e-6) {
      rim.push_back(edge);
    }
  }
  return rim;
}

// The rim of `whole`, broken by `tool` (cut out, or joined) into `edges` edges
// of one contour, rounded and chamfered by 1.5.
void check_rim(const char* what, const TopoDS_Shape& whole, const TopoDS_Shape& tool, bool cut, std::size_t edges = 1) {
  CHECK(port::valid(whole));
  if (whole.IsNull() || tool.IsNull()) {
    return;
  }
  const TopoDS_Shape body = combined(whole, tool, cut, edges == 1);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const double                   before = port::volume_of(body);
  const std::vector<TopoDS_Edge> rim    = rim_of(body);
  CHECK(rim.size() == edges);
  for (const bool chamfer : {false, true}) {
    const auto dressed = [chamfer](const TopoDS_Shape& shape) {
      return chamfer ? port::chamfered(shape, rim_of(shape), 1.5) : port::rounded(shape, rim_of(shape), 1.5);
    };
    const TopoDS_Shape first = dressed(whole);
    CHECK(port::valid(first));
    const TopoDS_Shape exact  = first.IsNull() ? first : combined(first, tool, cut, false);
    const TopoDS_Shape result = dressed(body);
    CHECK(!exact.IsNull());
    CHECK(port::valid(result));
    if (exact.IsNull() || result.IsNull()) {
      continue;
    }
    const double wanted = port::volume_of(exact);
    const double volume = port::volume_of(result);
    std::printf("%s, %s: volume %.6f of %.6f, %d faces\n", what, chamfer ? "chamfer" : "fillet", volume, wanted,
                port::count_of(result, TopAbs_FACE));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(port::count_of(result, TopAbs_SHELL) == 1);
    CHECK(std::abs(volume - wanted) <= 1e-3);
    // The input as it was.
    CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
  }
}

void test_disc_rim_past_a_boss_and_over_a_notch_with_flat_sides() {
  const TopoDS_Shape whole = combined(cylinder(), plate(3.0), false, true);
  for (const bool cut : {false, true}) {
    std::printf("%s\n", cut ? "notches" : "bosses");
    check_rim("three sides", whole, block(6.0, -1.0, 5.0), cut);
    check_rim("square", whole, block(10.0, -1.0, 5.0), cut);
  }
}

void test_disc_rim_over_a_groove_along_the_radii() {
  const TopoDS_Shape whole = combined(cylinder(), plate(3.0), false, true);
  check_rim("30 degrees", whole, groove(19.0, 25.0, 30.0), true);
  check_rim("40 degrees", whole, groove(19.0, 25.0, 40.0), true);
  check_rim("100 degrees", whole, groove(19.0, 25.0, 100.0), true);
  check_rim("150 degrees", whole, groove(19.0, 25.0, 150.0), true);
}

void test_groove_in_a_rim_of_two_edges_and_of_three() {
  // The disc's side parted in the groove, and a quarter turn from it.
  for (const double from : {0.0, 90.0}) {
    BRepBuilderAPI_MakeWire outline;
    outline.Add(arc(20.0, from, from + 180.0));
    outline.Add(arc(20.0, from + 180.0, from + 360.0));
    CHECK(outline.IsDone());
    const TopoDS_Shape whole = combined(prism(outline.Wire(), 12.0), plate(3.0), false, false);
    check_rim(from == 0.0 ? "two edges" : "three edges", whole, groove(19.0, 25.0, 40.0), true, from == 0.0 ? 2 : 3);
  }
}

void test_mouth_of_a_bore_with_a_keyway_and_a_groove() {
  const TopoDS_Shape whole = combined(plate(12.0), cylinder(), true, true);
  check_rim("bore with a keyway", whole, block(10.0, -2.0, 0.7), true);
  check_rim("bore with a groove", whole, groove(18.0, 21.0, 60.0), true);
}

} // namespace

MITCAD_PORT_TEST("7959", test_disc_rim_past_a_boss_and_over_a_notch_with_flat_sides);
MITCAD_PORT_TEST("7959", test_disc_rim_over_a_groove_along_the_radii);
MITCAD_PORT_TEST("7959", test_groove_in_a_rim_of_two_edges_and_of_three);
MITCAD_PORT_TEST("7959", test_mouth_of_a_bore_with_a_keyway_and_a_groove);
