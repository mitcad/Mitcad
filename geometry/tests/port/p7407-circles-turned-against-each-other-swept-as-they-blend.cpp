// SPDX-License-Identifier: MIT
// Port patch 7407 (mitcad#7407): a pipe shell through two circles that start at
// different places round the spine, less than a tenth of the way round apart.
//
// The kernel blends such circles turned as they are, narrower between. On the
// straight legs beside a bend it took them for one constant section and made
// the cylinder of the first, which did not meet the bend: the solid was
// invalid. Along one line the arcs of two half discs did not meet the half
// discs' flat side, two circles gave a cylinder that is no blend of them, and
// circles of two radii a cone wider than theirs.
//
// What the blend holds is known: t of the way, a section of radius a turned
// against one of radius b by an angle has the radius
// sqrt((1 - t)^2 a^2 + t^2 b^2 + 2 t (1 - t) a b cos(angle)).

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kLine = 40.0;

TopoDS_Edge leg(const gp_Pnt& a, const gp_Pnt& b) { return BRepBuilderAPI_MakeEdge(a, b).Edge(); }

TopoDS_Wire straight() { return BRepBuilderAPI_MakeWire(leg(gp_Pnt(0, 0, 0), gp_Pnt(0, 0, kLine))).Wire(); }

// A line of 5, a cubic blend out of one plane (tightest radius 17.81) and a
// line of 5, all tangent.
TopoDS_Wire line_blend_line() {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = gp_Pnt(0, -5, 0);
  poles(2) = gp_Pnt(0, -24.8, 0);
  poles(3) = gp_Pnt(-21, -50, 12.7);
  poles(4) = gp_Pnt(-21, -50, 32.5);
  const occ::handle<Geom_BezierCurve> blend = new Geom_BezierCurve(poles);
  return BRepBuilderAPI_MakeWire(leg(gp_Pnt(0, 0, 0), poles(1)), BRepBuilderAPI_MakeEdge(blend).Edge(),
                                 leg(poles(4), gp_Pnt(-21, -50, 37.5)))
      .Wire();
}

// The way to a place `angle` round the axis Z from X.
gp_Dir round_z(double angle) { return gp_Dir(std::cos(angle), std::sin(angle), 0); }

TopoDS_Wire circle(const gp_Pnt& center, const gp_Dir& axis, const gp_Dir& start, double radius) {
  return BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(center, axis, start), radius)).Edge()).Wire();
}

TopoDS_Wire half_disc(double z, double angle) {
  const gp_Circ whole(gp_Ax2(gp_Pnt(0, 0, z), gp_Dir(0, 0, 1), round_z(angle)), 10.0);
  const TopoDS_Edge arc = BRepBuilderAPI_MakeEdge(whole, 0.0, kPi).Edge();
  const BRepAdaptor_Curve curve(arc);
  return BRepBuilderAPI_MakeWire(arc, leg(curve.Value(kPi), curve.Value(0.0))).Wire();
}

TopoDS_Shape piped(const TopoDS_Wire& spine, const TopoDS_Wire& first, const TopoDS_Wire& last) {
  BRepOffsetAPI_MakePipeShell pipe(spine);
  pipe.SetMode(false);
  pipe.Add(first);
  pipe.Add(last);
  const TopoDS_Shape shell = port::built(pipe, "pipe shell");
  return !shell.IsNull() && pipe.MakeSolid() ? pipe.Shape() : TopoDS_Shape();
}

int faces_of(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  int count = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    count += BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == type ? 1 : 0;
  }
  return count;
}

// One valid solid of the volume, its edges near its faces (without the patch
// they lay millimeters off).
void check_solid(const char* what, const TopoDS_Shape& shape, double volume, double within = 1e-4) {
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  std::printf("%s: %.6f mm3, expected %.6f, largest tolerance %.2e\n", what, port::volume_of(shape), volume,
              port::max_tolerance(shape));
  CHECK(port::valid(shape));
  CHECK_NEAR_TOL(port::volume_of(shape), volume, within);
  CHECK(port::max_tolerance(shape) < 0.001);
}

// The share of a prism's volume the blend of a section and itself turned holds.
double share_of(double turn) { return 1.0 - (1.0 - std::cos(turn)) / 3.0; }

void test_circles_on_straight_legs_beside_a_bend() {
  const TopoDS_Wire spine = line_blend_line();
  const gp_Pnt end(-21, -50, 37.5);
  const TopoDS_Wire first = circle(gp_Pnt(0, 0, 0), gp_Dir(0, -1, 0), gp_Dir(1, 0, 0), 10.0);

  // Where the frame carries the first circle's start.
  BRepOffsetAPI_MakePipeShell alone(spine);
  alone.SetMode(false);
  alone.Add(first);
  NCollection_List<TopoDS_Shape> copies;
  alone.Simulate(2, copies);
  const TopExp_Explorer carried(copies.Last(), TopAbs_EDGE);
  const BRepAdaptor_Curve curve(TopoDS::Edge(carried.Current()));
  const gp_Vec start(end, curve.Value(curve.FirstParameter()));
  const double turn = start.Angle(gp_Vec(1, 0, 0));
  std::printf("the starts are %.4f degrees apart\n", turn * 180.0 / kPi);
  CHECK(turn > 0.4 && turn < 0.2 * kPi);

  GProp_GProps along;
  BRepGProp::LinearProperties(spine, along);
  const double prism = 100.0 * kPi * along.Mass();
  // (Along a curve the kernel blends by its parameter, not its length: 0.6
  // thousandths less here. Not turned they hold 3.8 percent more.)
  check_solid("circles turned beside a bend",
              piped(spine, first, circle(end, gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), 10.0)), prism * share_of(turn), 1e-3);
  // Started at the same place they are one section, the legs cylinders.
  const TopoDS_Shape matched = piped(spine, first, circle(end, gp_Dir(0, 0, 1), gp_Dir(start), 10.0));
  check_solid("circles not turned beside a bend", matched, prism);
  CHECK(faces_of(matched, GeomAbs_Cylinder) == 2);
}

void test_turned_along_one_line() {
  const double turn = kPi / 9.0;
  const gp_Dir up(0, 0, 1);
  const TopoDS_Wire first = circle(gp_Pnt(0, 0, 0), up, round_z(0.0), 10.0);
  check_solid("half discs", piped(straight(), half_disc(0.0, 0.0), half_disc(kLine, turn)),
              50.0 * kPi * kLine * share_of(turn));
  const TopoDS_Shape cone = piped(straight(), first, circle(gp_Pnt(0, 0, kLine), up, round_z(0.0), 20.0));
  check_solid("circles of 10 and 20", cone, kPi * kLine * (100.0 + 400.0 + 200.0) / 3.0);
  CHECK(faces_of(cone, GeomAbs_Cone) == 1);
  check_solid("circles of 10 and 20, turned",
              piped(straight(), first, circle(gp_Pnt(0, 0, kLine), up, round_z(turn), 20.0)),
              kPi * kLine * (100.0 + 400.0 + 200.0 * std::cos(turn)) / 3.0);
}

// Starts 1e-6 mm apart, measured round the circle, are the same.
void test_how_far_apart_starts_are_the_same() {
  const gp_Dir up(0, 0, 1);
  const TopoDS_Wire first = circle(gp_Pnt(0, 0, 0), up, round_z(0.0), 10.0);
  for (const double gap : {0.5e-6, 2.0e-6}) {
    const TopoDS_Shape shape = piped(straight(), first, circle(gp_Pnt(0, 0, kLine), up, round_z(gap / 10.0), 10.0));
    check_solid(gap < 1.0e-6 ? "inside the limit" : "outside the limit", shape, 100.0 * kPi * kLine);
    CHECK(faces_of(shape, GeomAbs_Cylinder) == (gap < 1.0e-6 ? 1 : 0));
  }
  // Past a tenth of the way round the circles are cut at each other's starts:
  // the pieces are the same sections, wherever their circles start.
  const TopoDS_Shape cut = piped(straight(), first, circle(gp_Pnt(0, 0, kLine), up, round_z(kPi / 1.8), 10.0));
  check_solid("a hundred degrees apart", cut, 100.0 * kPi * kLine);
  CHECK(faces_of(cut, GeomAbs_Cylinder) == 2);
}

} // namespace

MITCAD_PORT_TEST("7407", test_circles_on_straight_legs_beside_a_bend);
MITCAD_PORT_TEST("7407", test_turned_along_one_line);
MITCAD_PORT_TEST("7407", test_how_far_apart_starts_are_the_same);
