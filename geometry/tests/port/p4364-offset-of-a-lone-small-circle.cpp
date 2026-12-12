// SPDX-License-Identifier: MIT
// Port patch 4364: the offset of a face bounded by a lone closed circle
// (BRepFill_OffsetWire) is made as a circle whatever the circle's radius.
// Before, Init told such a face by trying an offset of 1, which fails for a
// circle of radius 1 or less run the way the face's material lies, and then
// computed the map of bisectors of the lone circle, crashing in
// MAT2d_Mat2d::CreateMat (a segmentation fault: without the patch this test
// ends at the first inward offset). GitHub mitcad/Mitcad#1510: a sketch
// circle of diameter 1 extruded with a Profile Offset.
//
// The faces of circles of radius 0.5 (normal +z and -z) and 1 in the plane
// z = 0, and of radius 5 as the control, offset with BRepOffsetAPI_MakeOffset
// (sharp and round joins, as MitCad's profile offset asks): 0.1 outward and
// inward and half the radius inward give one closed edge, a circle of the
// radius plus or less the distance (its length 2 pi r to 1e-9 relative); an
// inward offset of the radius or more is not done.

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_JoinType.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

TopoDS_Face disc(double radius, double normal_z) {
  const gp_Circ circle(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, normal_z)), radius);
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(circle).Edge();
  return BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
}

// The face's offset by `distance` (positive outward) is one closed circle
// edge of radius `expected`; with `expected` 0 the offset is not done.
void check_offset(double radius, double normal_z, double distance, GeomAbs_JoinType join, double expected) {
  std::printf("radius %g (normal %+g) offset %g, %s joins\n", radius, normal_z, distance,
              join == GeomAbs_Arc ? "round" : "sharp");
  BRepOffsetAPI_MakeOffset offset(disc(radius, normal_z), join);
  offset.Perform(distance);
  if (expected <= 0.0) {
    CHECK(!offset.IsDone() || offset.Shape().IsNull());
    return;
  }
  CHECK(offset.IsDone());
  if (!offset.IsDone()) {
    return;
  }
  const TopoDS_Shape& result = offset.Shape();
  CHECK(port::count_of(result, TopAbs_EDGE) == 1);
  TopExp_Explorer edges(result, TopAbs_EDGE);
  CHECK(edges.More());
  if (!edges.More()) {
    return;
  }
  const TopoDS_Edge edge = TopoDS::Edge(edges.Current());
  const BRepAdaptor_Curve curve(edge);
  CHECK(curve.GetType() == GeomAbs_Circle);
  CHECK(BRep_Tool::IsClosed(edge));
  if (curve.GetType() == GeomAbs_Circle) {
    CHECK(std::abs(curve.Circle().Radius() - expected) <= 1.0e-9 * expected);
  }
  const double length = GCPnts_AbscissaPoint::Length(curve);
  CHECK(std::abs(length - 2.0 * test::kPi * expected) <= 1.0e-9 * length);
}

void check_circle(double radius, double normal_z) {
  for (const GeomAbs_JoinType join : {GeomAbs_Intersection, GeomAbs_Arc}) {
    check_offset(radius, normal_z, 0.1, join, radius + 0.1);
    check_offset(radius, normal_z, -0.1, join, radius - 0.1);
    check_offset(radius, normal_z, -radius / 2.0, join, radius / 2.0);
    check_offset(radius, normal_z, -radius, join, 0.0);
    check_offset(radius, normal_z, -radius - 0.1, join, 0.0);
  }
}

void test_circle_of_radius_half_is_offset_as_a_circle() {
  check_circle(0.5, 1.0);
  check_circle(0.5, -1.0);
}

void test_circle_of_radius_one_is_offset_as_a_circle() { check_circle(1.0, 1.0); }

void test_circle_of_radius_five_as_before() { check_circle(5.0, 1.0); }

} // namespace

MITCAD_PORT_TEST("4364", test_circle_of_radius_half_is_offset_as_a_circle);
MITCAD_PORT_TEST("4364", test_circle_of_radius_one_is_offset_as_a_circle);
MITCAD_PORT_TEST("4364", test_circle_of_radius_five_as_before);
