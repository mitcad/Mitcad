// SPDX-License-Identifier: MIT
// The Rounded closed shell of a spline block with a boss thinner than twice
// the wall beside its side and a ball on top (mitcad#4918, stress item of
// mitcad#4487; built in 0.88.0, "the shell produced an invalid shape" in
// 0.89.0).
//
// The body: the closed fitted spline through (1200, 0), (909, 606),
// (0, 720), (-909, 606), (-1200, 0), (-789, -526), (0, -880), (789, -526)
// (the curve the sketch's fit gives, its poles and knots as MitCad builds
// them; closed at (1200, 0), where the side's seam runs) extruded 1000; a
// Cylinder 150 across and 150 tall joined on the top, its centre at
// x 1124.99999, where its rim would touch the spline at (1200, 0); a Sphere
// 260 across joined at the top's centre. The side leans at (1200, 0), so a
// sliver of the cylinder's bottom pokes out past it, and of the cylinder's
// foot circle an arc under a tenth of a micrometre long is left between
// its seam's end and the side's closing point.
//
// The Shell (mitcad#4417's seams_moved_from_lone_edges) took that arc, all
// of it within 1e-4 of the seam's line, for an edge along the line and
// turned the boss's seam to the far side; the kernel's Rounded wall of that
// body came out with a shell of two faces as its solid (invalid). Of the
// body as it is, the wall is right. Now no seam is moved, and the wall is
// one valid solid with the exact cavity: the points 77 or more inside the
// body,
// - the spline's 2D offset 77 inward, extruded from z 77 to 923;
// - round the ball's axis above z 923, the points 77 or more from the
//   circle where the ball meets the top: the cylinder of radius 130 from
//   z 923 to 1000 less the quarter disc of radius 77 round that circle
//   turned about the axis (Pappus), and the ball 53 in radius above;
// - under the boss, a dimple above z 923: the points 77 or more from the
//   circle of its foot (inside the spindle the tube round it leaves about
//   the boss's axis, up to z 982.5) and 77 or more inside the spline, built
//   with OCCT's revolution and common.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_OffsetCurve.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/moved_seams.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kBossX = 1124.99999;
constexpr double kBossRadius = 75.0;
constexpr double kBall = 130.0;
constexpr double kWall = 77.0;

// The volumes and areas as MitCad reports them (mass_properties, the
// analysis library's integrals). OCCT's adaptive integration to a set
// precision measured this body 3 % short (2923033324 for 3013532263: the
// spline's area is 3006280.16, the boss and the half ball add 7252000) and
// its wall 2 % off.
double volume_of(const TopoDS_Shape& shape) { return std::abs(mass_properties(Shape(shape)).volume); }

double area_of(const TopoDS_Shape& shape) { return std::abs(mass_properties(Shape(shape)).area); }

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-6);
  return classifier.State() == TopAbs_IN;
}

// The closed fitted spline (see the head of the file): cubic, closed at
// (1200, 0), with the sketch's chord-length knots.
occ::handle<Geom_BSplineCurve> outline() {
  const double poles[11][2] = {
    {1200.0, 0.0},
    {1227.015841517122, 213.88474021993503},
    {904.43657653872594, 831.35542109334335},
    {0.0, 655.77371510788544},
    {-904.43657653872606, 831.35542109334335},
    {-1362.5835805842103, -45.614592918634195},
    {-741.43721111663069, -592.51407585705465},
    {0.0, -1042.2461859354669},
    {741.43721111663035, -592.51407585705488},
    {1173.1737301009753, -212.38389945344679},
    {1200.0, 0.0},
  };
  const double knots[9] = {0.0,
                           0.10770871942787719,
                           0.25449118685530497,
                           0.40127365428273276,
                           0.50898237371060995,
                           0.61593529524071577,
                           0.75449118685530492,
                           0.89304707846989417,
                           1.0};
  NCollection_Array1<gp_Pnt> p(1, 11);
  for (int i = 0; i < 11; ++i) {
    p.SetValue(i + 1, gp_Pnt(poles[i][0], poles[i][1], 0.0));
  }
  NCollection_Array1<double> k(1, 9);
  NCollection_Array1<int> m(1, 9);
  for (int i = 0; i < 9; ++i) {
    k.SetValue(i + 1, knots[i]);
    m.SetValue(i + 1, i == 0 || i == 8 ? 4 : 1);
  }
  return new Geom_BSplineCurve(p, k, m, 3);
}

// The extruded spline with its faces named as the Extrude names them.
ShapePtr block(const occ::handle<Geom_BSplineCurve>& curve) {
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(curve).Edge();
  const TopoDS_Face floor = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire()).Face();
  BRepPrimAPI_MakePrism prism(floor, gp_Vec(0.0, 0.0, 1000.0));
  std::vector<Shape::NamedFace> faces;
  faces.push_back({prism.FirstShape(), {"F2:start(r{c9})"}});
  faces.push_back({prism.LastShape(), {"F2:end(r{c9})"}});
  for (const TopoDS_Shape& side : prism.Generated(edge)) {
    faces.push_back({side, {"F2:side(c9)"}});
  }
  return std::make_shared<Shape>(prism.Shape(), faces);
}

Frame at(const gp_Pnt& origin) {
  Frame frame;
  frame.origin = origin;
  return frame;
}

ShapePtr made(const std::string& feature, PrimitiveKind kind, const gp_Pnt& origin, double a, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = kind;
  spec.frame = at(origin);
  spec.a = a;
  spec.c = c;
  return primitive(spec);
}

ShapePtr joined(const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(BooleanOp::Join, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// The face inside the spline moved kWall inward (the smaller of its two
// offsets), at z 0.
TopoDS_Face inner_face(const occ::handle<Geom_BSplineCurve>& curve) {
  TopoDS_Face inner;
  double area = -1.0;
  for (const double d : {kWall, -kWall}) {
    occ::handle<Geom_OffsetCurve> moved = new Geom_OffsetCurve(curve, d, gp_Dir(0.0, 0.0, 1.0));
    const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(moved).Edge();
    const TopoDS_Face face = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire()).Face();
    const double a = area_of(face);
    if (area < 0.0 || a < area) {
      area = a;
      inner = face;
    }
  }
  return inner;
}

// The dimple under the boss: about its axis, from z 1000 - kWall up to the
// tube round its foot (the circle of radius kWall about (kBossRadius, 1000)
// in the axis's half plane), within kWall inside the spline.
TopoDS_Shape dimple(const TopoDS_Face& inner) {
  const double low = 1000.0 - kWall;
  const double top = 1000.0 - std::sqrt(kWall * kWall - kBossRadius * kBossRadius);
  const gp_Pnt axis_low(kBossX, 0.0, low);
  const gp_Pnt axis_top(kBossX, 0.0, top);
  const gp_Pnt rim(kBossX + kBossRadius, 0.0, low);
  const double a0 = std::atan2(top - 1000.0, -kBossRadius);
  const double a1 = -0.5 * std::acos(-1.0);
  const double am = 0.5 * (a0 + a1);
  const gp_Pnt mid(kBossX + kBossRadius + kWall * std::cos(am), 0.0, 1000.0 + kWall * std::sin(am));
  const occ::handle<Geom_TrimmedCurve> arc = GC_MakeArcOfCircle(axis_top, mid, rim).Value();
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(axis_low, axis_top).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(arc).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(rim, axis_low).Edge());
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape turned =
      BRepPrimAPI_MakeRevol(profile, gp_Ax1(gp_Pnt(kBossX, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0))).Shape();
  gp_Trsf up;
  up.SetTranslation(gp_Vec(0.0, 0.0, low));
  const TopoDS_Shape raised = BRepBuilderAPI_Transform(inner, up, true).Shape();
  const TopoDS_Shape band = BRepPrimAPI_MakePrism(raised, gp_Vec(0.0, 0.0, kWall)).Shape();
  return BRepAlgoAPI_Common(turned, band).Shape();
}

void test_rounded_shell_of_a_boss_beside_a_spline_side() {
  const occ::handle<Geom_BSplineCurve> curve = outline();
  ShapePtr body = joined(block(curve), made("F3", PrimitiveKind::Cylinder, gp_Pnt(kBossX, 0.0, 1000.0),
                                            kBossRadius, 150.0));
  body = joined(body, made("F4", PrimitiveKind::Sphere, gp_Pnt(0.0, 0.0, 1000.0), kBall, 0.0));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  // The side, the bottom, the top, the ball, the boss's side, top and the
  // sliver of its bottom; of the boss's foot circle the arc on the top, the
  // arc along the sliver and the speck between the seam and the side's
  // closing point.
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(body->face_count() == 7);
  CHECK(body->edge_count() == 13);
  const double body_volume = volume_of(body->occt());
  std::printf("the body: %d faces, %d edges, %.3f mm3\n", body->face_count(), body->edge_count(), body_volume);
  // The body as the model builds it from the item's sketch and features.
  CHECK(std::abs(body_volume - 3013532263.134) <= 1e-6 * body_volume);
  // No edge runs along a seam's line: no seam is moved.
  CHECK(detail::seams_moved_from_lone_edges(*body) == nullptr);
  ShellSpec spec;
  spec.inside = kWall;
  spec.rounded = true;
  ShapePtr result;
  try {
    result = shell("F5", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the rounded shell of the block with the boss failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  // The boss, whose wall does not fit under its side and top, is said to be
  // left solid.
  bool said = false;
  for (const std::string& note : result->notes()) {
    std::printf("note: %s\n", note.c_str());
    said = said || note.find("the body is left solid there") != std::string::npos;
  }
  CHECK(said);
  const TopoDS_Shape& shelled = result->occt();
  CHECK(BRepCheck_Analyzer(shelled).IsValid());
  CHECK(count_of(shelled, TopAbs_SOLID) == 1);
  CHECK(count_of(shelled, TopAbs_SHELL) == 2);
  // The body's 7 faces and the cavity's 6: the side, the bottom and the top
  // moved in, the ball's rest, the tube round the ball's foot and the part
  // of the tube round the boss's foot over the dimple.
  CHECK(count_of(shelled, TopAbs_FACE) == 13);
  const TopoDS_Face inside = inner_face(curve);
  const double prism = area_of(inside) * (1000.0 - 2.0 * kWall);
  const double rest = kBall - kWall;
  const double round = kPi * kBall * kBall * kWall -
                       2.0 * kPi * (kBall - 4.0 * kWall / (3.0 * kPi)) * (kPi * kWall * kWall / 4.0) +
                       2.0 / 3.0 * kPi * rest * rest * rest;
  const double bump = volume_of(dimple(inside));
  const double cavity = prism + round + bump;
  const double measured = body_volume - volume_of(shelled);
  std::printf("rounded shell of the block with the boss: cavity %.1f mm3, exact %.1f mm3 (the dimple %.1f)\n",
              measured, cavity, bump);
  // The dimple some 53400 mm3, about 2.5e-5 of the cavity.
  CHECK(bump > 5.0e4 && bump < 5.7e4);
  CHECK(std::abs(measured - cavity) <= 1e-6 * cavity);
  // Hollow in the ball's rest, the wall above it; hollow in the dimple,
  // the wall above it; the wall beside the side under the boss and in the
  // boss; hollow in the middle.
  CHECK(!in_solid(shelled, gp_Pnt(0.0, 0.0, 1050.0)));
  CHECK(in_solid(shelled, gp_Pnt(0.0, 0.0, 1056.0)));
  CHECK(!in_solid(shelled, gp_Pnt(1105.0, 0.0, 940.0)));
  CHECK(in_solid(shelled, gp_Pnt(1105.0, 0.0, 955.0)));
  CHECK(in_solid(shelled, gp_Pnt(1140.0, 0.0, 930.0)));
  CHECK(in_solid(shelled, gp_Pnt(kBossX, 0.0, 1075.0)));
  CHECK(!in_solid(shelled, gp_Pnt(0.0, 0.0, 500.0)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_rounded_boss_beside_spline_side) {
  test::guarded("test_rounded_shell_of_a_boss_beside_a_spline_side",
                test::test_rounded_shell_of_a_boss_beside_a_spline_side);
  if (test::failures == 0) {
    std::puts("test_shell_rounded_boss_beside_spline_side: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
