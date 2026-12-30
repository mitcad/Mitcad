// SPDX-License-Identifier: MIT
// Port patch 7122 (mitcad#7122), its walk along one parameter: a plane that
// crosses a very thin face cuts it from edge to edge.
//
// The reported bodies have faces 0.00005 mm wide, left where two pipes'
// sections end side by side. The end plane of the neighbouring copy crosses
// them. On such a face the walk of a plane with a spline goes along the thin
// parameter; the other one changes by less than its number's last digit.
// The next step was taken from that change, which was exactly 0: the line
// ended halfway across, the section stayed open there and the two copies
// were not joined.
//
// Here a half round post, 3 mm in radius and 200 mm high, whose round side
// has a strip `strip` rad wide between two faces. A plane at half its height
// leans by a little, which makes the height change along the strip by about
// the last digit. The post was not cut at all, as if the plane missed it,
// with a result that the checker finds valid.
//
// Beside the case: a level plane, a plane that leans enough for the height
// to count, a plane that leans along another direction, and thinner strips.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Solid.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRadius = 3.0;   // mm
constexpr double kHeight = 200.0; // mm
constexpr double kCut    = 150.0; // mm, the plane's height on the post's axis
constexpr double kFirst  = 0.2;   // rad, where the round side begins
constexpr double kStrip  = 1.0;   // rad, where the strip begins
constexpr double kLast   = 2.5;   // rad, where the round side ends

// The post, its round side of three faces, as splines.
TopoDS_Shape post(double strip) {
  const gp_Circ circle(gp_Ax2(gp::Origin(), gp::DZ(), gp::DX()), kRadius);
  const auto    at = [](double angle) {
    return gp_Pnt(kRadius * std::cos(angle), kRadius * std::sin(angle), 0.0);
  };
  BRepBuilderAPI_MakeWire outline;
  outline.Add(BRepBuilderAPI_MakeEdge(circle, kFirst, kStrip).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(circle, kStrip, kStrip + strip).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(circle, kStrip + strip, kLast).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(at(kLast), gp::Origin()).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(gp::Origin(), at(kFirst)).Edge());
  CHECK(outline.IsDone());
  if (!outline.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Face  bottom = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape solid  = BRepPrimAPI_MakePrism(bottom, gp_Vec(0.0, 0.0, kHeight)).Shape();
  return BRepBuilderAPI_NurbsConvert(solid, true).Shape();
}

TopoDS_Shape result_of(BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& object,
                       const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.Build();
  CHECK(operation.IsDone());
  return operation.IsDone() ? operation.Shape() : TopoDS_Shape();
}

void check_part(const char* what, const TopoDS_Shape& part, double height) {
  if (part.IsNull()) {
    return;
  }
  const double whole  = 0.5 * kRadius * kRadius * (kLast - kFirst) * height;
  const double held   = port::volume_of(part);
  const int    solids = port::count_of(part, TopAbs_SOLID);
  const int    faces  = port::count_of(part, TopAbs_FACE);
  std::printf("%s: %d solids, %d faces, volume %.4f of %.4f\n", what, solids, faces, held, whole);
  CHECK(port::valid(part));
  CHECK(solids == 1);
  CHECK(faces == 7);
  CHECK(std::abs(held - whole) <= 0.05); // a lean of 1e-3 rad moves up to 0.02 mm3
}

void test_leaning_plane_cuts_a_thin_strip_across() {
  for (const double strip : {5.0e-5, 1.7e-5, 5.0e-6}) {
    const TopoDS_Shape body = post(strip);
    if (body.IsNull()) {
      continue;
    }
    CHECK(port::valid(body));
    for (const double towards : {1.0, 0.3, 2.57}) {
      for (const double lean : {3.0e-8, 1.0e-7, 2.0e-7, 4.0e-7, 0.0, 1.0e-6, 1.0e-3}) {
        const gp_Dir up(-std::sin(towards) * lean, std::cos(towards) * lean, 1.0);
        const TopoDS_Face plane =
            BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0.0, 0.0, kCut), up), -20.0, 20.0, -20.0, 20.0).Face();
        const TopoDS_Shape above = BRepPrimAPI_MakeHalfSpace(plane, gp_Pnt(0.0, 0.0, 300.0)).Solid();
        char               what[120];
        std::snprintf(what, sizeof what, "strip %.1e mm, plane leaning %.0e towards %.2f", kRadius * strip,
                      lean, towards);
        std::printf("%s\n", what);
        BRepAlgoAPI_Cut cut;
        check_part("  below", result_of(cut, body, above), kCut);
        BRepAlgoAPI_Common common;
        check_part("  above", result_of(common, body, above), kHeight - kCut);
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7122", test_leaning_plane_cuts_a_thin_strip_across);
