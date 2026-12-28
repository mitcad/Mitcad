// SPDX-License-Identifier: MIT
// Port patch 6733 (mitcad#6733, follow-up of mitcad#6614): sharp offsets of a
// plate with rounded corners under a ruled loft in one surface up to a circle,
// inside by other depths than the plate is thick, and outside. The body is
// p6614's.
//
// What stops each without the patch is told cause by cause in
// opencascade-patch-tests.md, section 6733.
//
// Without the patch none of the four offsets is done.
//
// And a drum with a bore through its side, 2 inside, which was done before the
// patch: the patch's first form put the seam's vertex in the place of the rim's
// own where the two are one, and no such body had an offset.
//
// Expected: done, one valid closed shell of the number of faces left, its
// edges as far from the body's faces as the offset is deep, and the volume of
// the OCCT lab's run (the loft's parallel has none in closed form; the
// distance is what the dimensions give).
// And BRepLib::SameParameter by itself (mitcad#7431), the step that stops the
// offset outside.
// All with sharp joins (BRepOffset_MakeOffset, Skin, tolerance 1e-6), as
// MitCad's Shell builds its cavity.
//
// Every offset has a body of its own: the offset writes into its input.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgo.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <GeomAbs_Shape.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_Array1.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);

struct Body {
  double length;    // half of the plate, along X
  double width;     // half of the plate, along Y
  double corner;    // the radius of its corners
  double thickness; // of the plate, from Z = 0
  double radius;    // of the circle the loft ends in
  double height;    // of the circle's centre
  double tilt;      // of the circle about Y, in degrees
  int start;        // the outline's point the loft's seam starts at, 0 to 7
};

// The outline's point `i` of its eight, at this height.
gp_Pnt point_of(const Body& b, int i, double z) {
  const double x = b.length - b.corner;
  const double y = b.width - b.corner;
  const gp_Pnt points[8] = {{x, -b.width, z},  {b.length, -y, z},  {b.length, y, z},  {x, b.width, z},
                            {-x, b.width, z}, {-b.length, y, z}, {-b.length, -y, z}, {-x, -b.width, z}};
  return points[i % 8];
}

// The plate's outline at this height, from its point `start` on: four quarter
// circles and four lines.
TopoDS_Wire outline_of(const Body& b, double z) {
  const double x = b.length - b.corner;
  const double y = b.width - b.corner;
  BRepBuilderAPI_MakeWire wire;
  for (int i = 0; i < 8; ++i) {
    const int at = (i + b.start) % 8;
    if (at % 2 == 1) {
      wire.Add(BRepBuilderAPI_MakeEdge(point_of(b, at, z), point_of(b, at + 1, z)).Edge());
    } else {
      // from -90, 0, 90 and 180 degrees
      const double from = 0.5 * kPi * (at / 2 - 1);
      const gp_Pnt centre(at == 0 || at == 2 ? x : -x, at == 2 || at == 4 ? y : -y, z);
      const gp_Circ circle(gp_Ax2(centre, gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), b.corner);
      wire.Add(BRepBuilderAPI_MakeEdge(circle, from, from + 0.5 * kPi).Edge());
    }
  }
  return wire.IsDone() ? wire.Wire() : TopoDS_Wire();
}

// The plate and the loft on it, one solid of 11 faces.
TopoDS_Shape body_of(const Body& b) {
  const TopoDS_Wire bottom = outline_of(b, 0.0);
  const TopoDS_Wire top = outline_of(b, b.thickness);
  CHECK(!bottom.IsNull() && !top.IsNull());
  if (bottom.IsNull() || top.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape plate =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(bottom, true).Face(), gp_Vec(0, 0, b.thickness)).Shape();
  // the circle starts over the outline's first point
  const gp_Pnt first = point_of(b, b.start, 0.0);
  const double a = b.tilt * kPi / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, b.height), gp_Dir(-std::sin(a), 0, std::cos(a)),
                    gp_Dir(first.X() * std::cos(a), first.Y(), first.X() * std::sin(a)));
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(BRepAlgo::ConcatenateWire(top, GeomAbs_C1));
  loft.AddWire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(gp_Circ(axes, b.radius)).Edge()).Wire());
  loft.Build();
  CHECK(loft.IsDone());
  if (!loft.IsDone()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Fuse fuse(plate, loft.Shape());
  const bool fused = fuse.IsDone() && !fuse.HasErrors();
  CHECK(fused);
  const TopExp_Explorer solids(fused ? fuse.Shape() : TopoDS_Shape(), TopAbs_SOLID);
  return fused && solids.More() ? solids.Current() : TopoDS_Shape();
}

TopoDS_Shape shell_of(const TopoDS_Shape& body) {
  const TopExp_Explorer shells(body, TopAbs_SHELL);
  return shells.More() ? shells.Current() : TopoDS_Shape();
}

// The body's offset by this distance, inside where negative; null where it is
// not done or raises.
TopoDS_Shape offset_by(double distance, const TopoDS_Shape& body) {
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(body, distance, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape();
    if (maker.IsDone()) {
      return maker.Shape();
    }
    std::printf("  not done (error %d)\n", static_cast<int>(maker.Error()));
  } catch (const Standard_Failure& failure) {
    std::printf("  the offset raised: %s\n", failure.what());
  }
  return TopoDS_Shape();
}

// The offset by this distance (inside where negative) is one valid closed shell
// of this many faces and this volume. Every sampled point of its edges lies
// that far from the body's faces; outside, a sharp corner reaches farther.
void check_offset(const char* what, double distance, const Body& dimensions, int faces, double expected) {
  std::printf("%s\n", what);
  const TopoDS_Shape body = body_of(dimensions);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 11);
  const TopoDS_Shape side = shell_of(body);
  const TopoDS_Shape result = offset_by(distance, body);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  int shells = 0;
  for (TopExp_Explorer it(result, TopAbs_SHELL); it.More(); it.Next()) {
    CHECK(it.Current().Closed());
    builder.Add(solid, it.Current());
    ++shells;
  }
  CHECK(shells == 1);
  CHECK(port::valid(solid));
  std::printf("  %d faces, expected %d\n", port::count_of(solid, TopAbs_FACE), faces);
  CHECK(port::count_of(solid, TopAbs_FACE) == faces);
  GProp_GProps props;
  BRepGProp::VolumeProperties(solid, props, true);
  const double volume = std::abs(props.Mass());
  std::printf("  the volume %.3f, expected %.3f\n", volume, expected);
  CHECK(std::abs(volume - expected) < 2.0e-3 * expected);
  double nearest = 1.0e9;
  double farthest = 0.0;
  for (TopExp_Explorer e(solid, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    for (const double part : {0.0, 0.13, 0.5, 0.71}) {
      const double at = curve.FirstParameter() + part * (curve.LastParameter() - curve.FirstParameter());
      const BRepExtrema_DistShapeShape apart(BRepBuilderAPI_MakeVertex(curve.Value(at)).Vertex(), side);
      nearest = std::min(nearest, apart.Value());
      farthest = std::max(farthest, apart.Value());
    }
  }
  std::printf("  its edges %.5f to %.5f from the body's faces\n", nearest, farthest);
  const double depth = std::abs(distance);
  CHECK(nearest > depth - 0.01);
  CHECK(farthest < (distance < 0.0 ? depth + 0.01 : 1.8 * depth));
}

// Shallower than the plate is thick: the bottom's offset lies below the places
// where the loft's crease turns from convex to concave.
void test_shallower_than_the_plate() {
  check_offset("the plate 64 x 26 x 2, 1.9 inside", -1.9, {32, 13, 4, 2, 19, 42, 25, 1}, 7, 42464.0);
}

// Deeper than the plate is thick: every corner vanishes, and of the two long
// sides a strip in the middle stays.
void test_deeper_than_the_plate() {
  check_offset("the plate 64 x 26 x 2, 2.1 inside", -2.1, {32, 13, 4, 2, 19, 42, 25, 1}, 5, 41026.0);
}

// The loft bends with a radius of 1.68, just more than the offset is deep.
void test_nearly_as_deep_as_the_loft_bends() {
  check_offset("the plate 56 x 24 x 3, 1.5 inside", -1.5, {28, 12, 3, 3, 10, 25, 20, 3}, 11, 14278.0);
}

void test_outside() {
  check_offset("the plate 64 x 26 x 2, 1 outside", 1.0, {32, 13, 4, 2, 19, 42, 25, 1}, 11, 66756.0);
}

// A drum 100 across and 120 high, a bore 6 across from radius 30 out through its
// side at this angle, 2 inside: the drum 2 smaller all round less the tube 10
// across round the bore. The rim's offset is one closed section, which the
// bore's seam meets at the section's own vertex.
void test_bore_through_a_drums_side() {
  for (const double degrees : {15.0, 90.0}) {
    std::printf("a drum with a bore at %.0f degrees, 2 inside\n", degrees);
    const double a = degrees * kPi / 180.0;
    const gp_Dir out(std::cos(a), std::sin(a), 0);
    const gp_Ax2 axes(gp_Pnt(30 * std::cos(a), 30 * std::sin(a), 60), out, gp_Dir(-std::sin(a), std::cos(a), 0));
    BRepAlgoAPI_Cut cut(BRepPrimAPI_MakeCylinder(50, 120).Shape(), BRepPrimAPI_MakeCylinder(axes, 3, 25).Shape());
    const bool made = cut.IsDone() && !cut.HasErrors();
    CHECK(made);
    const TopExp_Explorer solids(made ? cut.Shape() : TopoDS_Shape(), TopAbs_SOLID);
    const TopoDS_Shape result = made && solids.More() ? offset_by(-2.0, solids.Current()) : TopoDS_Shape();
    CHECK(!result.IsNull());
    if (result.IsNull()) {
      continue;
    }
    CHECK(port::valid(result));
    CHECK(port::count_of(result, TopAbs_FACE) == 5);
    GProp_GProps props;
    BRepGProp::VolumeProperties(result, props);
    // The tube from radius 28 to the side at 48: over its section, 48 less a
    // quarter of 5 squared over twice 48, to the first order.
    const double expected = kPi * 48 * 48 * 116 - kPi * 25 * (20 - 6.25 / 96);
    std::printf("  the volume %.1f, expected %.1f\n", std::abs(props.Mass()), expected);
    CHECK(std::abs(std::abs(props.Mass()) - expected) < 2.0);
  }
}

// The step that stops the offset outside, by itself: BRepLib::SameParameter of
// an edge 10 long on a plane, whose parameter runs through the middle 8 in a
// ten-thousandth of its range. The curve on the plane runs with it, 0.044
// beside it at most, near its start. Parametrised by its length it can't be
// fitted to the edge. Without the patch that one was stored, 3.9 away from the
// edge, under the tolerance of the curve before it.
void test_same_parameter_keeps_the_curve_its_tolerance_is_of() {
  std::printf("an edge with an uneven parameter on a plane\n");
  const double steep = 1.0e-4;
  const double x[10] = {0, 1.0 / 3, 2.0 / 3, 1, 1 + 2 * steep / 3, 9 - 2 * steep / 3, 9, 28.0 / 3, 29.0 / 3, 10};
  NCollection_Array1<gp_Pnt> poles(1, 10);
  NCollection_Array1<gp_Pnt2d> flat(1, 10);
  for (int i = 1; i <= 10; ++i) {
    poles.SetValue(i, gp_Pnt(x[i - 1], 0, 0));
    flat.SetValue(i, gp_Pnt2d(x[i - 1], i == 2 ? 0.1 : 0.0));
  }
  NCollection_Array1<double> knots(1, 4);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, 0.5);
  knots.SetValue(3, 0.5 + steep);
  knots.SetValue(4, 1.0);
  NCollection_Array1<int> times(1, 4);
  times.SetValue(1, 4);
  times.SetValue(2, 3);
  times.SetValue(3, 3);
  times.SetValue(4, 4);
  const occ::handle<Geom_BSplineCurve> curve(new Geom_BSplineCurve(poles, knots, times, 3));
  const occ::handle<Geom2d_BSplineCurve> beside(new Geom2d_BSplineCurve(flat, knots, times, 3));
  const occ::handle<Geom_Plane> plane(new Geom_Plane(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(curve).Edge();
  BRep_Builder builder;
  builder.UpdateEdge(edge, beside, plane, TopLoc_Location(), 1.0e-7);
  builder.SameParameter(edge, false);
  BRepLib::SameParameter(edge, 1.0e-7);
  CHECK(BRep_Tool::SameParameter(edge));
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> stored = BRep_Tool::CurveOnSurface(edge, plane, TopLoc_Location(), first, last);
  CHECK(!stored.IsNull());
  if (stored.IsNull()) {
    return;
  }
  double farthest = 0.0;
  for (int i = 0; i <= 100; ++i) {
    const double at = 0.01 * i;
    if (i == 50) {
      continue; // the steep place
    }
    const gp_Pnt2d on = stored->Value(at);
    farthest = std::max(farthest, curve->Value(at).Distance(plane->Value(on.X(), on.Y())));
  }
  const double tolerance = BRep_Tool::Tolerance(edge);
  std::printf("  the curve %.4f from the edge, its tolerance %.4f\n", farthest, tolerance);
  CHECK(farthest < 0.045);
  CHECK(farthest <= tolerance);
  CHECK(tolerance < 0.07);
}

} // namespace

MITCAD_PORT_TEST("6733", test_shallower_than_the_plate);
MITCAD_PORT_TEST("6733", test_deeper_than_the_plate);
MITCAD_PORT_TEST("6733", test_nearly_as_deep_as_the_loft_bends);
MITCAD_PORT_TEST("6733", test_outside);
MITCAD_PORT_TEST("6733", test_bore_through_a_drums_side);
MITCAD_PORT_TEST("6733", test_same_parameter_keeps_the_curve_its_tolerance_is_of);
