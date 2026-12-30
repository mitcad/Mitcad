// SPDX-License-Identifier: MIT
// Port patch 7700 (mitcad#7700, follow-up of mitcad#7576): sharp offsets of a
// box with a bore across the edge between its top and a side (outside), and of a
// step with a boss that runs into its wall (inside).
//
// Without the patch both are not done. The bore's rim in the side is two edges,
// split by the bore's seam; its offset lies wholly past it, and the two edges'
// images became the other half of their section. The boss's offset does not reach
// the wall's: the edges between them have no image, and neither closed.
//
// Expected: one valid closed shell with the offsets of the box or the step and
// of the bore or the boss, its volume to the last digits, every point of its edges
// as far from the body as the offset is deep. All with sharp joins
// (BRepOffset_MakeOffset, Skin, tolerance 1e-6), as MitCad's Shell builds its
// cavity; the hollowed step is the other caller (MakeThickSolid).
//
// Every offset has a body of its own: the offset writes into its input.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_JoinType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);

TopoDS_Shape solid_of(const TopoDS_Shape& shape) {
  const TopExp_Explorer solids(shape, TopAbs_SOLID);
  return solids.More() ? solids.Current() : TopoDS_Shape();
}

TopoDS_Shape cylinder(const gp_Pnt& from, const gp_Dir& along, double radius, double length) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(from, along), radius, length).Shape();
}

TopoDS_Shape fused(const TopoDS_Shape& one, const TopoDS_Shape& other) {
  BRepAlgoAPI_Fuse fuse(one, other);
  return fuse.IsDone() ? solid_of(fuse.Shape()) : TopoDS_Shape();
}

TopoDS_Shape cut(const TopoDS_Shape& from, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Cut without(from, tool);
  return without.IsDone() ? solid_of(without.Shape()) : TopoDS_Shape();
}

// 40 x 40 x 20, its bottom at Z = 0.
TopoDS_Shape box() { return BRepPrimAPI_MakeBox(gp_Pnt(-20, -20, 0), gp_Pnt(20, 20, 20)).Shape(); }

// The box with a second one on it behind Y = 5, up to Z = 40: a floor at Z = 20
// and a wall at Y = 5.
TopoDS_Shape step() {
  ShapeUpgrade_UnifySameDomain unify(
      fused(box(), BRepPrimAPI_MakeBox(gp_Pnt(-20, 5, 20), gp_Pnt(20, 20, 40)).Shape()));
  unify.Build();
  return solid_of(unify.Shape());
}

// A blind bore along the bisector of the edge at X = 20, Z = 20.
TopoDS_Shape with_bore_across_the_edge(double radius) {
  return cut(box(), cylinder(gp_Pnt(10, 0, 10), gp_Dir(1, 0, 1), radius, 40.0));
}

// A boss on the floor up to Z = 30, its axis 1 before the wall.
TopoDS_Shape with_boss_in_the_wall(double radius) {
  return fused(step(), cylinder(gp_Pnt(0, 4, 10), gp_Dir(0, 0, 1), radius, 20.0));
}

// A groove down the wall from its top to Z = 25, its axis 1 behind the wall.
TopoDS_Shape with_groove_in_the_wall(double radius) {
  return cut(step(), cylinder(gp_Pnt(0, 6, 25), gp_Dir(0, 0, 1), radius, 40.0));
}

// The body's offset by this distance, inside where negative, or with `open`
// the body hollowed from its face at Z = 0; null where it is not done.
TopoDS_Shape offset_by(BRepOffset_MakeOffset& maker, double distance, const TopoDS_Shape& body, bool open = false) {
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(body, distance, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    for (TopExp_Explorer faces(body, TopAbs_FACE); open && faces.More(); faces.Next()) {
      Bnd_Box bounds;
      BRepBndLib::Add(faces.Current(), bounds);
      if (bounds.CornerMax().Z() < 0.1) {
        maker.AddFace(TopoDS::Face(faces.Current()));
      }
    }
    if (open) {
      maker.MakeThickSolid();
    } else {
      maker.MakeOffsetShape();
    }
    if (maker.IsDone()) {
      return maker.Shape();
    }
    std::printf("  not done (error %d)\n", static_cast<int>(maker.Error()));
  } catch (const Standard_Failure& failure) {
    std::printf("  the offset raised: %s\n", failure.what());
  }
  return TopoDS_Shape();
}

// The offset is one valid closed shell of this many faces and this volume, every
// sampled point of its edges as far from the body's faces as the offset is deep.
void check_offset(const char* what, double distance, const TopoDS_Shape& body, int faces, double expected) {
  std::printf("%s\n", what);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  const int before = port::count_of(body, TopAbs_EDGE);
  BRepOffset_MakeOffset maker;
  const TopoDS_Shape result = offset_by(maker, distance, body);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  for (TopExp_Explorer shells(result, TopAbs_SHELL); shells.More(); shells.Next()) {
    CHECK(shells.Current().Closed());
  }
  const double volume = std::abs(port::volume_of(result));
  std::printf("  %d faces, expected %d; the volume %.4f, expected %.4f\n", port::count_of(result, TopAbs_FACE), faces,
              volume, expected);
  CHECK(port::count_of(result, TopAbs_FACE) == faces);
  CHECK(std::abs(volume - expected) < 1.0e-3);
  const TopExp_Explorer sides(body, TopAbs_SHELL);
  double nearest = 1.0e9;
  for (TopExp_Explorer e(result, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    for (const double part : {0.0, 0.13, 0.5, 0.71}) {
      const double at = curve.FirstParameter() + part * (curve.LastParameter() - curve.FirstParameter());
      const BRepExtrema_DistShapeShape apart(BRepBuilderAPI_MakeVertex(curve.Value(at)).Vertex(), sides.Current());
      nearest = std::min(nearest, apart.Value());
    }
  }
  std::printf("  its edges %.5f or more from the body's faces\n", nearest);
  CHECK(nearest > std::abs(distance) - 1.0e-4);
  // The body is as it was, and its history whole: each cylinder of it wider than
  // the offset is deep has its own offset, a cylinder too.
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_EDGE) == before);
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() != GeomAbs_Cylinder || surface.Cylinder().Radius() <= std::abs(distance)) {
      continue;
    }
    const NCollection_List<TopoDS_Shape>& made = maker.Generated(f.Current());
    CHECK(made.Extent() == 1);
    CHECK(made.Extent() == 1 && BRepAdaptor_Surface(TopoDS::Face(made.First())).GetType() == GeomAbs_Cylinder);
  }
}

const double kStepInside = 35.0 * 35.0 * 15.0 + 35.0 * 10.0 * 20.0;
const double kBoxOutside = 45.0 * 45.0 * 25.0;

// The box's offset less what is left of the bore: from 2.5 above its bottom, along
// 45 degrees, to the two planes at 22.5, each cutting half of its end slanting.
double bore_left(double radius) {
  const double left = radius - 2.5;
  return kPi * left * left * (12.5 * std::sqrt(2.0) - 2.5) - 4.0 / 3.0 * left * left * left;
}

void test_bore_across_an_edge() {
  check_offset("a bore of radius 2.6 across an edge, 2.5 outside", 2.5, with_bore_across_the_edge(2.6), 8,
               kBoxOutside - bore_left(2.6));
  check_offset("the same of radius 4", 2.5, with_bore_across_the_edge(4.0), 8, kBoxOutside - bore_left(4.0));
}

// Nothing of the bore is left: the crease it stood across is one edge again.
void test_bore_across_an_edge_thinner_than_twice_the_offset() {
  check_offset("a bore of radius 2.4 across an edge, 2.5 outside", 2.5, with_bore_across_the_edge(2.4), 6, kBoxOutside);
}

// The boss's offset stands on the floor's, 10 high, and does not reach the wall's
// at Y = 7.5: with a radius of 5.9 it ends 0.1 before it.
void test_boss_in_a_wall() {
  check_offset("a boss of radius 2.6 in a wall, 2.5 inside", -2.5, with_boss_in_the_wall(2.6), 11,
               kStepInside + kPi * 0.1 * 0.1 * 10.0);
  check_offset("the same of radius 5.9", -2.5, with_boss_in_the_wall(5.9), 11, kStepInside + kPi * 3.4 * 3.4 * 10.0);
}

// The groove's offset stands behind the wall's, open at the top: a hole of radius
// 0.1 from Z = 27.5 to 42.5.
void test_groove_in_a_wall() {
  check_offset("a groove of radius 2.6 in a wall, 2.5 outside", 2.5, with_groove_in_the_wall(2.6), 11,
               kBoxOutside + 45.0 * 20.0 * 20.0 - kPi * 0.1 * 0.1 * 15.0);
}

// The step hollowed from its bottom, 2.5 thick, the boss's pin a part of the cavity.
void test_hollow_under_a_boss_in_a_wall() {
  std::printf("the step with the boss of radius 2.6 hollowed from below\n");
  const TopoDS_Shape body = with_boss_in_the_wall(2.6);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  const double whole = port::volume_of(body);
  BRepOffset_MakeOffset maker;
  const TopoDS_Shape result = offset_by(maker, -2.5, body, true);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  const double cavity = whole - std::abs(port::volume_of(result));
  const double expected = 35.0 * 35.0 * 17.5 + 35.0 * 10.0 * 20.0 + kPi * 0.1 * 0.1 * 10.0;
  std::printf("  the cavity %.4f, expected %.4f\n", cavity, expected);
  CHECK(std::abs(cavity - expected) < 1.0e-3);
}

} // namespace

MITCAD_PORT_TEST("7700", test_bore_across_an_edge);
MITCAD_PORT_TEST("7700", test_bore_across_an_edge_thinner_than_twice_the_offset);
MITCAD_PORT_TEST("7700", test_boss_in_a_wall);
MITCAD_PORT_TEST("7700", test_groove_in_a_wall);
MITCAD_PORT_TEST("7700", test_hollow_under_a_boss_in_a_wall);
