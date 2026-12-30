// SPDX-License-Identifier: MIT
// Port patch 7734 (mitcad#7734, follow-up of mitcad#7700): sharp offsets of round
// bosses and bores whose offset has other faces beside each other than the body.
//
// A step with a boss as high as its wall and a box with half a round boss, inside;
// a box with a bore that leans over an edge, outside. Beside them a boss so wide
// that its offset still meets the wall's, but far round it, and a bore across a
// corner. Without the patch none of them is done. The limits (mitcad#7842): a boss
// whose offset just meets the wall's and one whose offset just does not (done by
// patch 7700), and the leaning bore with a slot into its rim.
//
// Expected: one valid closed shell with the faces and the volume of the
// calculation, every point of its edges as far from the body as the offset is
// deep. All with sharp joins (BRepOffset_MakeOffset, Skin, tolerance 1e-6), as
// MitCad's Shell builds its cavity; the hollowed step is the other caller
// (MakeThickSolid).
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

TopoDS_Shape unified(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return shape;
  }
  ShapeUpgrade_UnifySameDomain unify(shape);
  unify.Build();
  return solid_of(unify.Shape());
}

// A boss on the step's floor up to this height, its axis 1 before the wall.
TopoDS_Shape with_boss_in_the_wall(double radius, double top) {
  return fused(step(), cylinder(gp_Pnt(0, 4, 10), gp_Dir(0, 0, 1), radius, top - 10.0));
}

// The same up to the wall's top, one face with its end.
TopoDS_Shape with_boss_as_high_as_its_wall() { return unified(with_boss_in_the_wall(2.6, 40.0)); }

// A groove all down the wall, its axis 1 behind it.
TopoDS_Shape with_groove_down_the_wall(double radius) {
  return unified(cut(step(), cylinder(gp_Pnt(0, 6, 20), gp_Dir(0, 0, 1), radius, 40.0)));
}

// Half a cylinder about the Z axis from Z = 10 to 40, its flat side at Y = 0.
TopoDS_Shape half_round(double radius) {
  return cut(cylinder(gp_Pnt(0, 0, 10), gp_Dir(0, 0, 1), radius, 30.0),
             BRepPrimAPI_MakeBox(gp_Pnt(-10, 0, 5), gp_Pnt(10, 20, 55)).Shape());
}

// A blind bore of radius 2.6 from this point of the box.
TopoDS_Shape with_bore(const gp_Pnt& from, const gp_Dir& along) {
  return cut(box(), cylinder(from, along, 2.6, 40.0));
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
// `round_left`: whether the body's cylinders have a part in it.
void check_offset(const char* what, double distance, const TopoDS_Shape& body, int faces, double expected,
                  bool round_left = true) {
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
  // the offset is deep has its own offset, a cylinder too, or none is left of it.
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_EDGE) == before);
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() != GeomAbs_Cylinder || surface.Cylinder().Radius() <= std::abs(distance)) {
      continue;
    }
    const NCollection_List<TopoDS_Shape>& made = maker.Generated(f.Current());
    CHECK(made.Extent() == (round_left ? 1 : 0));
    CHECK(made.IsEmpty() || BRepAdaptor_Surface(TopoDS::Face(made.First())).GetType() == GeomAbs_Cylinder);
  }
}

const double kBoxInside = 35.0 * 35.0 * 15.0;
const double kStepInside = kBoxInside + 35.0 * 10.0 * 20.0;
const double kBoxOutside = 45.0 * 45.0 * 25.0;
const double kPin = kPi * 0.1 * 0.1; // the section of what is left of a radius of 2.6

// The boss's offset, 10 high about Y = 4, stands in the wall's at Y = 7.5 as far as
// it reaches it.
void check_boss_in_the_wall(const char* what, double radius) {
  const double left = radius - 2.5, to_wall = 3.5;
  const double behind =
      left > to_wall ? left * left * std::acos(to_wall / left) - to_wall * std::sqrt(left * left - to_wall * to_wall)
                     : 0.0;
  check_offset(what, -2.5, with_boss_in_the_wall(radius, 30.0), 11, kStepInside + 10.0 * (kPi * left * left - behind));
}

// They meet 76 degrees round it, the boss and the wall do 9 degrees round.
void test_boss_whose_offset_meets_the_walls_far_round() {
  check_boss_in_the_wall("a boss of radius 6.1 in a wall, 2.5 inside", 6.1);
}

// The boss's face goes on past the line in which the offsets meet by a quarter of
// the way to the other one: the shorter that way, the nearer to the face's end the
// line lies. Just inside: they meet by 1e-6, and the two lines are 0.0053 apart. Just
// outside: the boss's offset stands 1e-6 before the wall's, a pin.
void test_boss_whose_offset_just_meets_the_walls_and_just_not() {
  check_boss_in_the_wall("a boss of radius 6.000001 in a wall, 2.5 inside", 6.000001);
  check_boss_in_the_wall("a boss of radius 5.999999 in a wall, 2.5 inside", 5.999999);
}

// Its end is a part of the wall's top: of the offset it is a disc of its own, and
// the wall, two faces of the body, is one.
void test_boss_as_high_as_its_wall() {
  check_offset("a boss of radius 2.6 as high as its wall, 2.5 inside", -2.5, with_boss_as_high_as_its_wall(), 10,
               kStepInside + 20.0 * kPin);
  check_offset("a groove of radius 2.6 all down a wall, 2.5 outside", 2.5, with_groove_down_the_wall(2.6), 10,
               kBoxOutside + 45.0 * 20.0 * 20.0 - 20.0 * kPin);
}

// The radius of 0.5 left lies past the flat's offset, 2.5 from the axis: nothing of
// the boss is left, nor of a pocket of that form outside.
void test_half_a_round() {
  check_offset("half a boss of radius 3, 2.5 inside", -2.5, fused(box(), half_round(3.0)), 6, kBoxInside, false);
  check_offset("a pocket of that form, 2.5 outside", 2.5, cut(box(), half_round(3.0)), 6, kBoxOutside, false);
}

// The bore's offset ends in the three planes' corner, each cutting a third of its
// end slanting.
void test_bore_across_a_corner() {
  check_offset("a bore of radius 2.6 across a corner, 2.5 outside", 2.5, with_bore(gp_Pnt(10, -10, 10), gp_Dir(1, -1, 1)),
               8, kBoxOutside - kPin * (12.5 * std::sqrt(3.0) - 2.5) + std::sqrt(6.0) * 0.1 * 0.1 * 0.1);
}

// It leaves the box's offset through the top alone, 0.8 beside the edge; the other
// one through the side.
void test_bore_that_leans_over_an_edge() {
  const double expected = kBoxOutside - kPin * (17.5 * std::sqrt(3.25) / 1.5 - 2.5);
  check_offset("a bore of radius 2.6 leaning to the top, 2.5 outside", 2.5, with_bore(gp_Pnt(10, 0, 5), gp_Dir(1, 0, 1.5)),
               8, expected);
  check_offset("the same leaning to the side", 2.5, with_bore(gp_Pnt(5, 0, 10), gp_Dir(1.5, 0, 1)), 8, expected);
}

// A third face at the rim: a slot in the top, 1 deep, runs into the bore. The offset
// closes it and is the same as without it. The two planes' rims lack 0.0008 radians
// of a whole turn with a slot 0.002 wide, and 0.0012 with one of 0.003.
void test_leaning_bore_with_a_slot_into_its_rim() {
  const double expected = kBoxOutside - kPin * (17.5 * std::sqrt(3.25) / 1.5 - 2.5);
  for (const double wide : {0.002, 0.003}) {
    std::printf("a slot %.3f wide\n", wide);
    const TopoDS_Shape slot =
        BRepPrimAPI_MakeBox(gp_Pnt(13, -0.5 * wide, 19), gp_Pnt(18, 0.5 * wide, 21)).Shape();
    check_offset("a leaning bore with a slot into its rim, 2.5 outside", 2.5,
                 cut(with_bore(gp_Pnt(10, 0, 5), gp_Dir(1, 0, 1.5)), slot), 8, expected);
  }
}

// The step hollowed from its bottom, 2.5 thick, the boss's pin a part of the cavity.
void test_hollow_under_a_boss_as_high_as_its_wall() {
  std::printf("the step with the boss of radius 2.6 as high as its wall hollowed from below\n");
  const TopoDS_Shape body = with_boss_as_high_as_its_wall();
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
  const double expected = 35.0 * 35.0 * 17.5 + 35.0 * 10.0 * 20.0 + 20.0 * kPin;
  std::printf("  the cavity %.4f, expected %.4f\n", cavity, expected);
  CHECK(std::abs(cavity - expected) < 1.0e-3);
}

} // namespace

MITCAD_PORT_TEST("7734", test_boss_whose_offset_meets_the_walls_far_round);
MITCAD_PORT_TEST("7734", test_boss_whose_offset_just_meets_the_walls_and_just_not);
MITCAD_PORT_TEST("7734", test_boss_as_high_as_its_wall);
MITCAD_PORT_TEST("7734", test_half_a_round);
MITCAD_PORT_TEST("7734", test_bore_across_a_corner);
MITCAD_PORT_TEST("7734", test_bore_that_leans_over_an_edge);
MITCAD_PORT_TEST("7734", test_leaning_bore_with_a_slot_into_its_rim);
MITCAD_PORT_TEST("7734", test_hollow_under_a_boss_as_high_as_its_wall);
