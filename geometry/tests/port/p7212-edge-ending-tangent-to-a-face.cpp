// SPDX-License-Identifier: MIT
// Port patch 7212 (mitcad#7212), what it leaves as it is: an edge that ends
// tangent to a face, with its vertex a hair on the other side of it. The test
// holds with and without the patch.
//
// A bar lies on a plate, inside its top. Its flat underside turns into a
// rounded side of radius r, tangent to the top, and the bar is 4e-10 mm lower
// than the top, as a rounding's section ends on a plane. The arc comes out of
// the top sqrt(2 * r * 4e-10) from its vertex, 8.9e-5 mm for r = 10, and the
// vertex is widened to there and no farther. The join is right with that. The
// patch was tried with vertices left narrow: the rounded rim of
// test_fillet_slot_mouths.cpp then had two vertices and two edges more, and
// was not valid once its faces were unified.
//
// Beside it: the bar exactly on the plate, where no tolerance grows.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The bar over x from -5 to 5 and y from -3, its underside `dip` below z = 0
// and its rounded side from y = 0 on, all tolerances `tolerance`.
TopoDS_Shape bar(double r, double dip, bool spline, double tolerance) {
  const double angle  = 1.2;
  const double height = 2.0 * r + 1.0;
  // From the lowest point, at the angle 0, towards y
  const gp_Circ circle(gp_Ax2(gp_Pnt(5.0, 0.0, r - dip), gp::DX(), gp_Dir(0.0, 0.0, -1.0)), r);
  const gp_Pnt  low(5.0, 0.0, -dip);
  const gp_Pnt  high(5.0, r * std::sin(angle), r - dip - r * std::cos(angle));

  BRepBuilderAPI_MakePolygon rest;
  rest.Add(high);
  rest.Add(gp_Pnt(5.0, high.Y(), height));
  rest.Add(gp_Pnt(5.0, -3.0, height));
  rest.Add(gp_Pnt(5.0, -3.0, -dip));
  rest.Add(low);
  BRepBuilderAPI_MakeWire outline(BRepBuilderAPI_MakeEdge(circle, 0.0, angle).Edge());
  outline.Add(rest.Wire());
  CHECK(outline.IsDone());
  if (!outline.IsDone()) {
    return TopoDS_Shape();
  }
  TopoDS_Shape body = BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(),
                                            gp_Vec(-10.0, 0.0, 0.0))
                          .Shape();
  if (spline) {
    body = BRepBuilderAPI_NurbsConvert(body, true).Shape();
  }
  ShapeFix_ShapeTolerance().SetTolerance(body, tolerance, TopAbs_EDGE);
  ShapeFix_ShapeTolerance().SetTolerance(body, tolerance, TopAbs_VERTEX);
  return body;
}

void test_edge_ending_tangent_to_a_face_widens_its_vertex_as_far_as_it_crosses() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-7.0, -14.0, -1.0), 14.0, 28.0, 1.0).Shape();
  for (const bool spline : {false, true}) {
    for (const double r : {1.0, 2.5, 10.0}) {
      for (const double dip : {4.0e-10, 0.0}) {
        for (const double tolerance : {1.0e-7, 5.0e-6}) {
          const TopoDS_Shape body = bar(r, dip, spline, tolerance);
          if (body.IsNull()) {
            continue;
          }
          NCollection_List<TopoDS_Shape> objects, tools;
          objects.Append(plate);
          tools.Append(body);
          BRepAlgoAPI_Fuse fuse;
          fuse.SetArguments(objects);
          fuse.SetTools(tools);
          fuse.SetNonDestructive(true);
          fuse.Build();
          CHECK(fuse.IsDone());
          if (!fuse.IsDone()) {
            continue;
          }
          const TopoDS_Shape joined = fuse.Shape();
          const double       both   = port::volume_of(plate) + port::volume_of(body);
          const double       held   = port::volume_of(joined);
          const double       widest = port::max_tolerance(joined);
          std::printf("%s side of radius %g, %.0e mm low, within %.0e: %d solids, %d faces, "
                      "volume %.5f of %.5f, tolerance %.3e\n",
                      spline ? "spline" : "round", r, dip, tolerance, port::count_of(joined, TopAbs_SOLID),
                      port::count_of(joined, TopAbs_FACE), held, both, widest);
          CHECK(port::valid(joined));
          CHECK(port::count_of(joined, TopAbs_SOLID) == 1);
          CHECK(port::count_of(joined, TopAbs_FACE) == 12);
          CHECK(std::abs(held - both) <= 1.0e-3);
          CHECK(widest <= std::max(1.1 * tolerance, 1.05 * std::sqrt(2.0 * r * dip)));
        }
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7212", test_edge_ending_tangent_to_a_face_widens_its_vertex_as_far_as_it_crosses);
