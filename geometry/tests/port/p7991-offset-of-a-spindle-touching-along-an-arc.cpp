// SPDX-License-Identifier: MIT
// Port patch 7991 (mitcad#7991, follow-up of mitcad#7902): offsets with sharp
// joins of a body with a spindle, a face revolved about an axis that its arc's
// circle crosses, which touches the next face along that arc.
//
// The arc's image is extended to 95 % of what is left of its circle before it is
// cut at its neighbours. Past the axis the offset of the spindle lies on the other
// side of its surface: without the patch the edge's curve there, twice the offset
// off the circle, gives the edge and its corners their tolerance, 8.66 at an
// offset of 4, in a body that passes the check.
//
// 1. The reported body (domed_sweep.hpp), its bottom open, 4 and 1 out and in: valid,
//    no edge or vertex wider than 0.0001, and the volume.
// 2. A second geometry, whose volumes are calculated: a bar 10 wide with a round top
//    (an arc of 60 degrees of a circle of 10), straight for 20 and then a quarter turn
//    about an axis below the circle's centre. The circle crosses the axis
//    acos(-distance / 10) from the top, and the extended arc ends at 172.5 degrees:
//    - 6 below: the axis at 126.9 degrees, far inside the extension;
//    - 9.85 below: at 170.1 degrees, just inside it;
//    - 9.95 below: at 174.3 degrees, just past it: the arc is extended whole, and the
//      result is right without the patch too.
//    Both ends open, 1 out and in.
// 3. Another caller: the same bar (6 below) with every face offset, none removed.

#include <cmath>
#include <cstdio>

#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GeomAbs_JoinType.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "domed_sweep.hpp"
#include "port_test.hpp"

namespace {

// The wall of the body with the faces removed; null where it is not done.
TopoDS_Shape wall_of(const TopoDS_Shape& body, const NCollection_List<TopoDS_Shape>& removed, double offset) {
  try {
    OCC_CATCH_SIGNALS
    BRepOffsetAPI_MakeThickSolid maker;
    maker.MakeThickSolidByJoin(body, removed, offset, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection);
    if (maker.IsDone()) {
      return maker.Shape();
    }
    std::printf("  not done\n");
  } catch (const Standard_Failure& failure) {
    std::printf("  the thick solid raised: %s\n", failure.what());
  }
  return TopoDS_Shape();
}

// `volume` 0: none is known, it is printed only.
void check_result(const TopoDS_Shape& result, double volume, double tolerance, double widest) {
  CHECK(port::valid(result));
  if (result.IsNull()) {
    return;
  }
  const double measured = std::abs(port::volume_of(result));
  const double width = port::max_tolerance(result);
  std::printf("  the volume %.6f, expected %.6f; the widest edge or vertex %.3g\n", measured, volume, width);
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(width < widest);
  CHECK(volume == 0.0 || std::abs(measured - volume) < tolerance);
}

void test_reported_body_with_a_spindle() {
  struct Case {
    double offset;
    double volume;
    double tolerance;
  };
  const TopoDS_Shape whole = port::domed_sweep::whole();
  CHECK(port::valid(whole));
  if (whole.IsNull()) {
    return;
  }
  // (4 and -4: the OCCT lab's, whose share of the spindle's face agrees with the one
  // calculated from the surfaces to 1e-6; -1: the lab's with that face on a torus)
  for (const Case& c : {Case{4.0, 35343.5754, 2.0e-3}, Case{1.0, 0.0, 0.0}, Case{-1.0, 7623.21, 1.0e-2},
                        Case{-4.0, 27780.2277, 2.0e-3}}) {
    std::printf("the reported body, %g\n", c.offset);
    // (a body of its own: the offset writes into its input)
    const TopoDS_Shape body = BRepBuilderAPI_Copy(whole).Shape();
    NCollection_List<TopoDS_Shape> removed;
    for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
      if (port::domed_sweep::at_bottom(faces.Current())) {
        removed.Append(faces.Current());
      }
    }
    CHECK(removed.Extent() == 1);
    check_result(wall_of(body, removed, c.offset), c.volume, c.tolerance, 1.0e-4);
  }
}

constexpr double kRadius = 10.0; // the round top's
constexpr double kHalf = 5.0;    // half the bar's width
constexpr double kLength = 20.0; // its straight part

// The bar's section in z = 0, from y = 0 up to the arc about the origin, extruded
// to z = -20 and turned a quarter about the line y = -axis_distance towards +z.
TopoDS_Shape bar(double axis_distance) {
  const double corner = std::sqrt(kRadius * kRadius - kHalf * kHalf);
  const gp_Pnt a(-kHalf, 0.0, 0.0);
  const gp_Pnt b(kHalf, 0.0, 0.0);
  const gp_Pnt c(kHalf, corner, 0.0);
  const gp_Pnt d(-kHalf, corner, 0.0);
  const gp_Circ circle(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), kRadius);
  BRepBuilderAPI_MakeWire outline;
  outline.Add(BRepBuilderAPI_MakeEdge(a, b).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(b, c).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(circle, test::kPi / 3.0, 2.0 * test::kPi / 3.0).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(d, a).Edge());
  CHECK(outline.IsDone());
  if (!outline.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape straight = BRepPrimAPI_MakePrism(section, gp_Vec(0.0, 0.0, -kLength)).Shape();
  // (about +x the top goes from +y towards +z)
  const gp_Ax1 axis(gp_Pnt(0.0, -axis_distance, 0.0), gp_Dir(1.0, 0.0, 0.0));
  const TopoDS_Shape turned = BRepPrimAPI_MakeRevol(section, axis, 0.5 * test::kPi).Shape();
  const TopoDS_Shape joined = port::domed_sweep::unified(port::domed_sweep::fused(straight, turned));
  CHECK(!joined.IsNull() && port::count_of(joined, TopAbs_SOLID) == 1);
  if (joined.IsNull()) {
    return joined;
  }
  TopExp_Explorer solids(joined, TopAbs_SOLID);
  return solids.More() ? solids.Current() : TopoDS_Shape();
}

// The bar grown by `offset` between the planes of its ends: the section's area
// times the length, and its first moment about the axis times the angle.
double bar_volume(double axis_distance, double offset) {
  const double r = kRadius + offset;
  const double w = kHalf + offset;
  const double under_arc = w * std::sqrt(r * r - w * w) + r * r * std::asin(w / r);
  const double area = under_arc + 2.0 * w * offset;
  const double moment = r * r * w - w * w * w / 3.0 + axis_distance * under_arc +
                        w * (2.0 * axis_distance * offset - offset * offset);
  return kLength * area + 0.5 * test::kPi * moment;
}

// What moving the two ends by `offset` adds: at the straight one the section's area
// times it; at the turned one, at the distance q from the axis, the angle asin(offset / q).
double ends_volume(double axis_distance, double offset) {
  const double r = kRadius + offset;
  const double w = kHalf + offset;
  // (the integral of q asin(offset / q))
  const auto within = [offset](double q) {
    return 0.5 * (q * q * std::asin(offset / q) + offset * std::sqrt(q * q - offset * offset));
  };
  constexpr int steps = 20000;
  double sum = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double x = -w + 2.0 * w * (i + 0.5) / steps;
    const double top = std::sqrt(r * r - x * x);
    sum += (top + offset) * offset + within(axis_distance + top) - within(axis_distance - offset);
  }
  return sum * 2.0 * w / steps;
}

void test_bar_turned_about_an_axis_its_top_crosses() {
  for (const double axis_distance : {6.0, 9.85, 9.95}) {
    for (const double offset : {1.0, -1.0}) {
      std::printf("the bar turned about an axis %g below, %g\n", axis_distance, offset);
      const TopoDS_Shape body = bar(axis_distance);
      CHECK(port::valid(body));
      if (body.IsNull()) {
        continue;
      }
      CHECK(std::abs(port::volume_of(body) - bar_volume(axis_distance, 0.0)) < 1.0e-3);
      // The two ends: a point inside each.
      NCollection_List<TopoDS_Shape> ends;
      for (const gp_Pnt& inside : {gp_Pnt(0.0, 5.0, -kLength), gp_Pnt(0.0, -axis_distance, axis_distance + 5.0)}) {
        const TopoDS_Shape vertex = BRepBuilderAPI_MakeVertex(inside).Shape();
        for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
          const BRepExtrema_DistShapeShape distance(vertex, faces.Current());
          if (distance.IsDone() && distance.Value() < 1.0e-6) {
            ends.Append(faces.Current());
          }
        }
      }
      CHECK(ends.Extent() == 2);
      const double expected = std::abs(bar_volume(axis_distance, offset) - bar_volume(axis_distance, 0.0));
      check_result(wall_of(body, ends, offset), expected, 5.0e-3, 1.0e-3);
    }
  }
}

void test_every_face_of_the_bar_offset() {
  constexpr double axis_distance = 6.0;
  for (const double offset : {1.0, -1.0}) {
    std::printf("every face of the bar, %g\n", offset);
    const TopoDS_Shape body = bar(axis_distance);
    CHECK(port::valid(body));
    if (body.IsNull()) {
      continue;
    }
    TopoDS_Shape result;
    try {
      OCC_CATCH_SIGNALS
      BRepOffset_MakeOffset maker;
      maker.Initialize(body, offset, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
      maker.MakeOffsetShape();
      if (maker.IsDone()) {
        result = maker.Shape();
      } else {
        std::printf("  not done (error %d)\n", static_cast<int>(maker.Error()));
      }
    } catch (const Standard_Failure& failure) {
      std::printf("  the offset raised: %s\n", failure.what());
    }
    CHECK(port::valid(result));
    if (result.IsNull()) {
      continue;
    }
    const double expected = bar_volume(axis_distance, offset) + ends_volume(axis_distance, offset);
    const double measured = std::abs(port::volume_of(result));
    const double width = port::max_tolerance(result);
    std::printf("  the volume %.6f, expected %.6f; the widest edge or vertex %.3g\n", measured, expected, width);
    CHECK(std::abs(measured - expected) < 5.0e-3);
    CHECK(width < 1.0e-2);
  }
}

} // namespace

MITCAD_PORT_TEST("7991", test_reported_body_with_a_spindle);
MITCAD_PORT_TEST("7991", test_bar_turned_about_an_axis_its_top_crosses);
MITCAD_PORT_TEST("7991", test_every_face_of_the_bar_offset);
