// SPDX-License-Identifier: MIT
// Port patch 7958 (mitcad#7958, follow-up of mitcad#7924): sharp offsets of round
// bores with a slot whose walls taper, or that goes on into a second bore, and of a
// slot nearly as wide as its bore, of which something is left.
//
// Without the patch a keyway whose walls taper by a millionth or more lost its bore
// from a result that was done and valid, the box's offset alone, or was not done; the
// others were not done.
//
// Expected: one valid closed shell with the faces and the volume of the calculation,
// every point of its edges as far from the body as the offset is deep. All with sharp
// joins (BRepOffset_MakeOffset, Skin, tolerance 1e-6), as MitCad's Shell builds its
// cavity. Every offset has a body of its own: the offset writes into its input.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_JoinType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);
const double kDeep = 2.5;

TopoDS_Shape solid_of(const TopoDS_Shape& shape) {
  const TopExp_Explorer solids(shape, TopAbs_SOLID);
  return solids.More() ? solids.Current() : TopoDS_Shape();
}

// The box 40 x 40 x 20, its bottom at Z = 0, less the tool, or with it.
TopoDS_Shape box() { return BRepPrimAPI_MakeBox(gp_Pnt(-20, -20, 0), gp_Pnt(20, 20, 20)).Shape(); }

TopoDS_Shape joined(const TopoDS_Shape& body, const TopoDS_Shape& tool, bool cut) {
  if (cut) {
    BRepAlgoAPI_Cut without(body, tool);
    return without.IsDone() ? solid_of(without.Shape()) : TopoDS_Shape();
  }
  BRepAlgoAPI_Fuse with(body, tool);
  return with.IsDone() ? solid_of(with.Shape()) : TopoDS_Shape();
}

TopoDS_Shape cylinder(const gp_Pnt& from, const gp_Dir& along, double radius) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(from, along), radius, 30.0).Shape();
}

// A bar this wide about Y = 0, from X = x1 to x2 and Z = z1 to 21.
TopoDS_Shape bar(double x1, double x2, double width, double z1 = 19.0) {
  return BRepPrimAPI_MakeBox(gp_Pnt(x1, -0.5 * width, z1), gp_Pnt(x2, 0.5 * width, 21.0)).Shape();
}

// A bar about Y = 0 from X = x1, w1 wide, to X = x2, w2 wide, from Z = z1 to z2.
TopoDS_Shape tapered(double x1, double w1, double x2, double w2, double z1, double z2) {
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(x1, -0.5 * w1, z1), gp_Pnt(x2, -0.5 * w2, z1), gp_Pnt(x2, 0.5 * w2, z1),
                                     gp_Pnt(x1, 0.5 * w1, z1), true);
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(0, 0, z2 - z1)).Shape();
}

// A bar right through the box whose walls lean: from X = -7 to 0, 1 wide at Z = -5
// and 2 at Z = 25.
TopoDS_Shape leaning_walls() {
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(-7, -0.5, -5), gp_Pnt(-7, 0.5, -5), gp_Pnt(-7, 1, 25),
                                     gp_Pnt(-7, -1, 25), true);
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(7, 0, 0)).Shape();
}

// The box with an upright bore right through it.
TopoDS_Shape bored(double radius, double x = 0.0) {
  return joined(box(), cylinder(gp_Pnt(x, 0, -5), gp_Dir(0, 0, 1), radius), true);
}

// Two bores of radius 4, 14 apart, with a slot from the one to the other from Z = z1.
TopoDS_Shape two_bores(double width, double z1) {
  const TopoDS_Shape both = joined(bored(4.0, -7.0), cylinder(gp_Pnt(7, 0, -5), gp_Dir(0, 0, 1), 4.0), true);
  return both.IsNull() ? both : joined(both, bar(-7, 7, width, z1), true);
}

// A bore or boss of radius 2.6 over the box's edge with a bar at its foot that
// widens towards it.
TopoDS_Shape leaning(bool bore) {
  const TopoDS_Shape round = joined(box(), cylinder(gp_Pnt(10, 0, 5), gp_Dir(1, 0, 1.5), 2.6), bore);
  return round.IsNull() ? round : joined(round, tapered(13, 0.5, 17, 0.6, 19, 21), bore);
}

// An upright bore or boss of radius 2.6 from Z = 5 with a slot or rib of 5.01 that
// ends flat at X = -1, where the round is 4.8 wide.
TopoDS_Shape nearly_as_wide(bool bore) {
  const TopoDS_Shape round = joined(box(), cylinder(gp_Pnt(0, 0, 5), gp_Dir(0, 0, 1), 2.6), bore);
  return round.IsNull() ? round : joined(round, bar(-7, -1, 5.01), bore);
}

// The body's offset by this distance, inside where negative; null where it is not
// done.
TopoDS_Shape offset_by(BRepOffset_MakeOffset& maker, double distance, const TopoDS_Shape& body) {
  try {
    OCC_CATCH_SIGNALS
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

// The offset is one valid closed shell of this many faces and this volume, every
// sampled point of its edges as far from the body's faces as the offset is deep,
// and the body is as it was. Each round has its own offset. `walls`: whether the
// walls of the slot or rib have a part in it.
void check_offset(const char* what, double distance, const TopoDS_Shape& body, int faces, double expected,
                  bool walls = false) {
  std::printf("%s\n", what);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  const int before = port::count_of(body, TopAbs_EDGE);
  BRepOffset_MakeOffset maker;
  const TopoDS_Shape result = offset_by(maker, distance, body);
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_EDGE) == before);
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
  // The history: a round has its own offset, a cylinder too, and a plane about
  // square to Y inside the box, a wall of the slot or rib, only where it is left.
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Cylinder) {
      const NCollection_List<TopoDS_Shape>& made = maker.Generated(f.Current());
      CHECK(made.Extent() == 1);
      CHECK(made.IsEmpty() || BRepAdaptor_Surface(TopoDS::Face(made.First())).GetType() == GeomAbs_Cylinder);
    } else if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Y()) > 0.9 &&
               std::abs(surface.Plane().Location().Y()) < 5.0) {
      CHECK(maker.Generated(f.Current()).IsEmpty() != walls);
    }
  }
}

const double kBoxInside = 35.0 * 35.0 * 15.0;
const double kBoxOutside = 45.0 * 45.0 * 25.0;

// 2 wide at the bore's axis, narrower or wider at the far end, by a millionth too: the
// body without the keyway.
void test_keyway_with_tapered_walls() {
  for (const double end : {1.0, 1.999, 2.000001, 2.01, 2.2}) {
    std::printf("%g wide at the far end: ", end);
    check_offset("a bore of radius 4 with a tapered keyway", kDeep,
                 joined(bored(4.0), tapered(-7, end, 0, 2.0, -5, 25), true), 8, kBoxOutside - kPi * 1.5 * 1.5 * 25.0);
  }
}

// Not closed by the patch: the offset may be not done, but is never without the bore.
void test_bore_is_never_lost() {
  const TopoDS_Shape bodies[] = {joined(bored(4.0), tapered(-7, 6.0, 0, 2.0, -5, 25), true),
                                 joined(bored(4.0), leaning_walls(), true)};
  for (const TopoDS_Shape& body : bodies) {
    std::printf("a bore of radius 4 with a keyway that is not closed\n");
    CHECK(!body.IsNull());
    if (body.IsNull()) {
      continue;
    }
    BRepOffset_MakeOffset maker;
    if (offset_by(maker, kDeep, body).IsNull()) {
      continue;
    }
    for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
      CHECK(BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() != GeomAbs_Cylinder ||
            !maker.Generated(f.Current()).IsEmpty());
    }
  }
}

// The floor of a slot 4.9 wide and 1 deep: a point over its middle is 2.86 from the
// slot's edges, but in the sharp join of each. The box's offset is whole without the
// floor's, and is not taken for one that lost a face.
void test_floor_under_a_sharp_join() {
  check_offset("a box with a slot of 4.9 and no bore", kDeep, joined(box(), bar(-7, 7, 4.9), true), 6, kBoxOutside);
}

// Right through, the bore at X = -7 has the slot at its seam and is one face, the
// other one is two, from its seam to the slot on each side. The last slot is just
// twice as wide as the offset is deep.
void test_slot_between_two_bores() {
  const double expected = kBoxOutside - 2.0 * kPi * 1.5 * 1.5 * 25.0;
  check_offset("two bores with a slot 1 deep between them", kDeep, two_bores(0.5, 19.0), 8, expected);
  check_offset("two bores with a slot right through", kDeep, two_bores(0.5, -5.0), 9, expected);
  check_offset("two bores with a slot of 2, 1 outside", 1.0, two_bores(2.0, -5.0), 9,
               42.0 * 42.0 * 22.0 - 2.0 * kPi * 9.0 * 22.0);
}

// The boss leaves the box's offset through its side at X = 17.5 and ends 2.5 before its
// own end, the bore leaves it through the top at Z = 22.5 and begins 2.5 above its floor.
void test_tapered_at_a_leaning_round() {
  const double along = std::sqrt(3.25);
  check_offset("a leaning boss with a tapered rib", -kDeep, leaning(false), 8,
               kBoxInside + kPi * 0.1 * 0.1 * (27.5 - 7.5 * along));
  check_offset("a leaning bore with a tapered slot", kDeep, leaning(true), 8,
               kBoxOutside - kPi * 0.1 * 0.1 * (17.5 / 1.5 * along - 2.5));
}

// The slot's end beside the bore, two strips at X = -1, moves to X = -3.5, past the
// bore's offset of radius 0.1: a pocket 0.01 wide, 1 long and 1 deep is left beside the
// whole bore, and a ridge like it beside the boss.
void test_slot_parted_from_its_round() {
  const double round = kPi * 0.1 * 0.1;
  check_offset("a bore of radius 2.6 with a slot of 5.01", kDeep, nearly_as_wide(true), 13,
               kBoxOutside - round * 15.0 - 0.01, true);
  check_offset("a boss of radius 2.6 with a rib of 5.01", -kDeep, nearly_as_wide(false), 13,
               kBoxInside + round * 15.0 + 0.01, true);
}

} // namespace

MITCAD_PORT_TEST("7958", test_keyway_with_tapered_walls);
MITCAD_PORT_TEST("7958", test_bore_is_never_lost);
MITCAD_PORT_TEST("7958", test_floor_under_a_sharp_join);
MITCAD_PORT_TEST("7958", test_slot_between_two_bores);
MITCAD_PORT_TEST("7958", test_tapered_at_a_leaning_round);
MITCAD_PORT_TEST("7958", test_slot_parted_from_its_round);
