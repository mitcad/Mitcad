// SPDX-License-Identifier: MIT
// A body swept along an arc tighter than its profile is deep, shelled with
// its flat bottom open (mitcad#4048, a reported design's body before its
// later features).
//
// The body, as the reported design builds it (its geometry rebuilt here
// with the kernel alone): a profile in z = 0 (x 0..17.45, y 0..32, its top
// an arc of radius 32 about the origin) swept, perpendicular, along three
// tangent arcs in x = 0: 32 about the origin (a quarter turn up), 85.69
// about z = -53.69, and 20 about y = -37.85, down to z = 0; the part below
// z = 0 cut away. The top is a sphere, a torus and, along the last arc
// (whose axis lies 20 from the path, nearer than the 32 of the profile's top
// arc), a circle revolved about an axis nearer its centre than its radius:
// a spindle torus, built as a surface of revolution. The sweep is built as
// the kernel revolves the three pieces (the last one only as far as the
// arc's axis: past it the profile sweeps below z = 0), fused, cut and
// unified, which gives the same faces as the reported sweep: six, among
// them that surface of revolution.
//
// The geometry kernel's sharp thick solid of it failed at any thickness,
// inside and outside ("the offset faces do not close up"); with the spindle
// face on its torus it builds (port patch 2457 offsets spindle tori), and
// the shell puts it there before the offset. Sharp 4 and 1 inside and 4
// outside, and Rounded 4 inside: one valid solid with the volume the kernel
// gives the same body on the torus, the wall where it should be (a point of
// the top sphere's radius 2 mm in from the surface lies in an inside wall of
// 4, one 6 mm in lies in the cavity), the bottom open.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The profile's top arc: radius 32 about the origin, from (W, H) to (0, 32).
constexpr double kRadius = 32.0;
constexpr double kWidth = 17.449568045995118;
constexpr double kHeight = 26.823731563826204;
// The second arc's axis (z) and radius, the third arc's axis (y), and where
// the second arc ends.
constexpr double kSecondAxis = -53.69267318488112;
constexpr double kSecondRadius = 85.69267318488112;
constexpr double kThirdAxis = -37.850021881593904;
constexpr double kJoinY = -49.373383634607485;
constexpr double kJoinZ = 16.34662454175742;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

// The profile in z = 0 from y = `low` up to its top arc.
TopoDS_Face profile(double low) {
  const gp_Pnt p0(0.0, low, 0.0);
  const gp_Pnt p1(kWidth, low, 0.0);
  const gp_Pnt p2(kWidth, kHeight, 0.0);
  const gp_Pnt p3(0.0, kRadius, 0.0);
  const gp_Circ circle(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), kRadius);
  const occ::handle<Geom_TrimmedCurve> arc = GC_MakeArcOfCircle(circle, p2, p3, true).Value();
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(p0, p1).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(p1, p2).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(arc).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(p3, p0).Edge());
  return BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
}

TopoDS_Shape turned(const TopoDS_Shape& shape, const gp_Ax1& axis, double angle) {
  gp_Trsf turn;
  turn.SetRotation(axis, angle);
  return BRepBuilderAPI_Transform(shape, turn, true).Shape();
}

// The body with its faces named N1, N2, ... in their order, and the name
// of its bottom (the face in z = 0) in `bottom`.
ShapePtr swept_body(std::string& bottom) {
  const gp_Dir x(1.0, 0.0, 0.0);
  const gp_Ax1 first(gp_Pnt(0.0, 0.0, 0.0), x);
  const gp_Ax1 second(gp_Pnt(0.0, 0.0, kSecondAxis), x);
  const gp_Ax1 third(gp_Pnt(0.0, kThirdAxis, 0.0), x);
  const double alpha = std::asin(-kJoinY / kSecondRadius);
  const double beta = kPi - std::atan2(kJoinZ, kJoinY - kThirdAxis);
  const TopoDS_Face whole = profile(0.0);
  const TopoDS_Shape a = BRepPrimAPI_MakeRevol(whole, first, kPi / 2.0).Shape();
  const TopoDS_Shape b = BRepPrimAPI_MakeRevol(turned(whole, first, kPi / 2.0), second, alpha).Shape();
  // Past the third arc's axis (20 in from the path) the profile sweeps below
  // z = 0, which is cut away.
  const TopoDS_Shape near_part = turned(turned(profile(kRadius - 20.0), first, kPi / 2.0), second, alpha);
  const TopoDS_Shape c = BRepPrimAPI_MakeRevol(near_part, third, beta).Shape();
  const TopoDS_Shape ab = BRepAlgoAPI_Fuse(a, b).Shape();
  const TopoDS_Shape abc = BRepAlgoAPI_Fuse(ab, c).Shape();
  const TopoDS_Shape below = BRepPrimAPI_MakeBox(gp_Pnt(-100.0, -100.0, -100.0), 200.0, 200.0, 100.0).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Cut(abc, below).Shape(), true, true, false);
  unify.Build();
  const TopoDS_Shape body = unify.Shape();
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const std::string name = "N" + std::to_string(++i);
    faces.push_back({f.Current(), {name}});
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == GeomAbs_Plane && std::abs(z0) < 1e-5 &&
        std::abs(z1) < 1e-5) {
      bottom = name;
    }
  }
  return std::make_shared<Shape>(body, faces);
}

// The direction from the origin to points of the top sphere checked.
gp_Pnt on_ray(double radius) {
  const double z = std::sqrt(1.0 - 0.25 * 0.25 - 0.5 * 0.5);
  return gp_Pnt(0.25 * radius, 0.5 * radius, z * radius);
}

void check_wall(const Shape& body, const std::string& bottom, double inside, double outside, bool rounded,
                double volume, double in_wall, double in_cavity) {
  ShellSpec spec;
  spec.faces = {bottom};
  spec.inside = inside;
  spec.outside = outside;
  spec.rounded = rounded;
  std::printf("shell %s, inside %g, outside %g\n", rounded ? "Rounded" : "Sharp", inside, outside);
  ShapePtr wall;
  try {
    wall = shell("F9", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the shell failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(wall != nullptr);
  if (!wall) {
    return;
  }
  CHECK(BRepCheck_Analyzer(wall->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(wall->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  CHECK_NEAR_TOL(volume_of(wall->occt()), volume, 1e-3);
  CHECK(in_solid(wall->occt(), on_ray(in_wall)));
  CHECK(!in_solid(wall->occt(), on_ray(in_cavity)));
  // The bottom open: just above it, well inside the body, is the cavity.
  CHECK(!in_solid(wall->occt(), gp_Pnt(8.0, 10.0, 0.5)));
}

void test_spindle_sweep_shells() {
  std::string bottom;
  const ShapePtr body = swept_body(bottom);
  CHECK(body != nullptr && BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(body->face_count() == 6);
  CHECK_NEAR_TOL(volume_of(body->occt()), 35575.2, 1e-4);
  CHECK(!bottom.empty());
  if (!body || bottom.empty()) {
    return;
  }
  // (Volumes as the kernel gives them for the same body on the torus,
  // OCCT lab, mitcad#4048.)
  check_wall(*body, bottom, 4.0, 0.0, false, 20394.9, 30.0, 26.0);
  check_wall(*body, bottom, 1.0, 0.0, false, 5790.76, 31.5, 30.0);
  check_wall(*body, bottom, 0.0, 4.0, false, 28089.9, 34.0, 30.0);
  check_wall(*body, bottom, 4.0, 0.0, true, 20394.9, 30.0, 26.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_spindle_sweep) {
  test::guarded("test_spindle_sweep_shells", test::test_spindle_sweep_shells);
  if (test::failures == 0) {
    std::puts("test_shell_spindle_sweep: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
