// SPDX-License-Identifier: MIT
// Port patch 4980 (mitcad#4980, follow-up of mitcad#4918): the arc join's
// closed offset of a body whose boss, thinner than twice the wall, stands at
// a side, its foot circle split away from the side.
//
// The body (the stress item of mitcad#4918): a closed fitted spline of
// eight points (about 2400 x 1600) extruded 1000; a cylinder 150 across and
// 150 tall fused on the top, its centre at x 1124.99999, where its rim would
// touch the spline at (1200, 0) (the side leans there, so a sliver of the
// cylinder's bottom pokes out past it); a ball 260 across fused at the top's
// centre. The closed offset 77 inside with the arc join (MitCad's Rounded
// shell): the boss's side collapses, and the tubes round its foot circle,
// one per edge of the circle, cut the side's offset.
//
// BRepOffset_Inter3d::ConnexIntByArc intersects a tube with the offsets of
// the faces at its edge's ends only. With the cylinder's seam towards the
// side, the foot is one arc from side to side, and its tube is cut by the
// side's offset. With the seam turned to the far side (as MitCad 0.89.0's
// seam move left it) the foot is also split at another angle: an arc of it
// ends at no edge of the side, only at the next arcs along the circle, and
// its tube was never cut by the side's offset. The side's offset then got
// part of its section with the tubes only, its loop did not close, the
// loops dropped its top, and the offset's solid was a shell of two faces
// (the side's offset and the bottom's), invalid.
//
// Expected, wherever the circle is split: one valid solid, the set of points
// 77 or more inside the body,
// - the spline's 2D offset 77 inward, extruded from z 77 to 923;
// - round the ball's axis above z 923, the points 77 or more from the
//   circle where the ball meets the top (to z 1000) and the ball 53 in
//   radius above (Pappus);
// - under the boss, a dimple above z 923: the points 77 or more from the
//   circle of its foot, inside the side's offset (a revolution's common
//   with the prism of the inner outline).
// The same with a box 2400 x 1600 x 1000 for the block and the cylinder 5
// past its side.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_OffsetCurve.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kBossRadius = 75.0;
constexpr double kBall = 130.0;
constexpr double kWall = 77.0;

// The volume by Gauss-Kronrod integration, as the lab measures it (the
// adaptive integration measured such spline bodies some per cent short,
// mitcad#4918).
double volume_gk(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumePropertiesGK(shape, props, 1e-9, false, false, false, false);
  return std::abs(props.Mass());
}

double area_gk(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props, 1e-9);
  return std::abs(props.Mass());
}

TopoDS_Shape solid_of(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return TopoDS_Shape();
  }
  TopExp_Explorer solids(shape, TopAbs_SOLID);
  return solids.More() ? solids.Current() : TopoDS_Shape();
}

// The closed fitted spline: cubic, closed at (1200, 0), with the sketch's
// chord-length knots (the curve of mitcad#4918's body).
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

TopoDS_Face face_in(const TopoDS_Edge& edge) {
  return BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire()).Face();
}

// The block and the face inside its outline moved kWall inward, at z 0.
struct Block {
  TopoDS_Shape shape;
  TopoDS_Face inner;
};

Block spline_block() {
  const occ::handle<Geom_BSplineCurve> curve = outline();
  Block block;
  block.shape = BRepPrimAPI_MakePrism(face_in(BRepBuilderAPI_MakeEdge(curve).Edge()), gp_Vec(0.0, 0.0, 1000.0)).Shape();
  double area = -1.0;
  for (const double d : {kWall, -kWall}) {
    occ::handle<Geom_OffsetCurve> moved = new Geom_OffsetCurve(curve, d, gp_Dir(0.0, 0.0, 1.0));
    const TopoDS_Face face = face_in(BRepBuilderAPI_MakeEdge(moved).Edge());
    const double a = area_gk(face);
    if (area < 0.0 || a < area) {
      area = a;
      block.inner = face;
    }
  }
  return block;
}

Block box_block() {
  Block block;
  block.shape = BRepPrimAPI_MakeBox(gp_Pnt(-1200.0, -800.0, 0.0), 2400.0, 1600.0, 1000.0).Shape();
  TopExp_Explorer faces(BRepPrimAPI_MakeBox(gp_Pnt(-1200.0 + kWall, -800.0 + kWall, 0.0), 2400.0 - 2.0 * kWall,
                                            1600.0 - 2.0 * kWall, 1.0)
                            .Shape(),
                        TopAbs_FACE);
  // (the box's bottom face: the first face at z 0)
  for (; faces.More(); faces.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(faces.Current(), props);
    if (std::abs(props.CentreOfMass().Z()) < 1e-9) {
      block.inner = TopoDS::Face(faces.Current());
      break;
    }
  }
  return block;
}

// The block with the boss at x `centre`, its side's seam towards `seam`, its
// foot and top circles split also at the angles `splits` (degrees), and the
// ball.
TopoDS_Shape body_of(const Block& block, double centre, const gp_Dir& seam, const std::vector<double>& splits) {
  const gp_Ax2 axis(gp_Pnt(centre, 0.0, 1000.0), gp_Dir(0.0, 0.0, 1.0), seam);
  const TopoDS_Shape boss = BRepPrimAPI_MakeCylinder(axis, kBossRadius, 150.0).Shape();
  const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, 1000.0), kBall).Shape();
  TopoDS_Shape body = solid_of(BRepAlgoAPI_Fuse(solid_of(BRepAlgoAPI_Fuse(block.shape, boss).Shape()), ball).Shape());
  if (body.IsNull() || splits.empty()) {
    return body;
  }
  NCollection_List<TopoDS_Shape> objects;
  objects.Append(body);
  NCollection_List<TopoDS_Shape> tools;
  for (const double degrees : splits) {
    const double a = degrees * kPi / 180.0;
    for (const double z : {1000.0, 1150.0}) {
      tools.Append(BRepBuilderAPI_MakeVertex(
                       gp_Pnt(centre + kBossRadius * std::cos(a), kBossRadius * std::sin(a), z))
                       .Vertex());
    }
  }
  BRepAlgoAPI_Splitter splitter;
  splitter.SetArguments(objects);
  splitter.SetTools(tools);
  splitter.Build();
  return splitter.IsDone() ? solid_of(splitter.Shape()) : TopoDS_Shape();
}

// The expected cavity: the inner outline's prism, the ball's part and the
// dimple under the boss (see the head of the file).
double cavity_of(const Block& block, double centre) {
  const double low = 1000.0 - kWall;
  const double top = 1000.0 - std::sqrt(kWall * kWall - kBossRadius * kBossRadius);
  const gp_Pnt axis_low(centre, 0.0, low);
  const gp_Pnt axis_top(centre, 0.0, top);
  const gp_Pnt rim(centre + kBossRadius, 0.0, low);
  const double a0 = std::atan2(top - 1000.0, -kBossRadius);
  const double a1 = -0.5 * kPi;
  const double am = 0.5 * (a0 + a1);
  const gp_Pnt mid(centre + kBossRadius + kWall * std::cos(am), 0.0, 1000.0 + kWall * std::sin(am));
  const occ::handle<Geom_TrimmedCurve> arc = GC_MakeArcOfCircle(axis_top, mid, rim).Value();
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(axis_low, axis_top).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(arc).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(rim, axis_low).Edge());
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape turned =
      BRepPrimAPI_MakeRevol(profile, gp_Ax1(gp_Pnt(centre, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0))).Shape();
  gp_Trsf up;
  up.SetTranslation(gp_Vec(0.0, 0.0, low));
  const TopoDS_Shape raised = BRepBuilderAPI_Transform(block.inner, up, true).Shape();
  const TopoDS_Shape band = BRepPrimAPI_MakePrism(raised, gp_Vec(0.0, 0.0, kWall)).Shape();
  const double dimple = volume_gk(BRepAlgoAPI_Common(turned, band).Shape());
  const double rest = kBall - kWall;
  const double round = kPi * kBall * kBall * kWall -
                       2.0 * kPi * (kBall - 4.0 * kWall / (3.0 * kPi)) * (kPi * kWall * kWall / 4.0) +
                       2.0 / 3.0 * kPi * rest * rest * rest;
  return area_gk(block.inner) * (1000.0 - 2.0 * kWall) + round + dimple;
}

bool inside(const TopoDS_Shape& solid, const gp_Pnt& point) {
  return BRepClass3d_SolidClassifier(solid, point, 1e-6).State() == TopAbs_IN;
}

void check_offset(const char* what, const Block& block, double centre, const gp_Dir& seam,
                  const std::vector<double>& splits, double expected) {
  const TopoDS_Shape body = body_of(block, centre, seam, splits);
  CHECK(port::valid(body));
  if (!port::valid(body)) {
    std::fprintf(stderr, "%s: the body is not valid\n", what);
    return;
  }
  BRepOffsetAPI_MakeOffsetShape maker;
  try {
    OCC_CATCH_SIGNALS
    maker.PerformByJoin(body, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Arc, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", what, failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s: the offset failed\n", what);
    return;
  }
  // The boss's collapsed offsets are left as loose shells beside the solid.
  CHECK(port::count_of(maker.Shape(), TopAbs_SOLID) == 1);
  const TopoDS_Shape inner = solid_of(maker.Shape());
  CHECK(port::valid(inner));
  if (inner.IsNull()) {
    return;
  }
  const double volume = volume_gk(inner);
  std::printf("%s: %d faces, the arc join's offset %.1f (expected %.1f)\n", what, port::count_of(inner, TopAbs_FACE),
              volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
  // Hollow in the middle, in the dimple and under the ball's part; the wall
  // above the dimple and beside the side under the boss.
  const double x = centre - 20.0;
  CHECK(inside(inner, gp_Pnt(0.0, 0.0, 500.0)));
  CHECK(inside(inner, gp_Pnt(0.0, 0.0, 1050.0)));
  CHECK(inside(inner, gp_Pnt(x, 0.0, 940.0)));
  CHECK(!inside(inner, gp_Pnt(x, 0.0, 975.0)));
  CHECK(!inside(inner, gp_Pnt(1140.0, 0.0, 930.0)));
}

void test_boss_foot_split_away_from_its_seam() {
  const gp_Dir towards(1.0, 0.0, 0.0);
  const gp_Dir away(-1.0, 0.0, 0.0);
  const gp_Dir aside(0.0, 1.0, 0.0);
  const Block spline = spline_block();
  const double spline_cavity = cavity_of(spline, 1124.99999);
  check_offset("spline, seam at 0", spline, 1124.99999, towards, {}, spline_cavity);
  check_offset("spline, seam at 180, split at 90", spline, 1124.99999, away, {90.0}, spline_cavity);
  check_offset("spline, seam at 180, split at 45", spline, 1124.99999, away, {45.0}, spline_cavity);
  const Block box = box_block();
  const double box_cavity = cavity_of(box, 1130.0);
  check_offset("box, seam at 0", box, 1130.0, towards, {}, box_cavity);
  check_offset("box, seam at 180, split at 90", box, 1130.0, away, {90.0}, box_cavity);
  check_offset("box, seam at 90, split at 180", box, 1130.0, aside, {180.0}, box_cavity);
}

} // namespace

MITCAD_PORT_TEST("4980", test_boss_foot_split_away_from_its_seam);
