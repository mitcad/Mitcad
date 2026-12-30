// SPDX-License-Identifier: MIT
// Port patch 7924 (mitcad#7924, follow-up of mitcad#7842): sharp offsets of a round
// bore with a narrow slot into it, outside, and of a round boss with a narrow rib at
// its foot, inside.
//
// The slot or rib is narrower than twice the offset, so the offset closes it: the
// result is that of the body without it. Without the patch those from 0.03 wide were
// not done, and a leaning boss with a rib was lost from a result that was done and
// valid, the box's offset alone.
//
// Expected: one valid closed shell with the faces and the volume of the
// calculation, every point of its edges as far from the body as the offset is
// deep. All with sharp joins (BRepOffset_MakeOffset, Skin, tolerance 1e-6), as
// MitCad's Shell builds its cavity; the hollowed box is the other caller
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
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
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

// A bar from X = 13 to 17 and Z = 19 to 21 that widens from 0.5 to 0.6.
TopoDS_Shape wedge() {
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(13, -0.25, 19), gp_Pnt(17, -0.3, 19), gp_Pnt(17, 0.3, 19),
                                     gp_Pnt(13, 0.25, 19), true);
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(0, 0, 2)).Shape();
}

// An upright bore or boss from Z = 5, with a slot into it or a rib at its foot,
// 1 deep or high. `over_seam`: on the side of the cylinder's seam.
TopoDS_Shape upright(bool bore, double radius, double width, bool over_seam = false) {
  const TopoDS_Shape round = joined(box(), cylinder(gp_Pnt(0, 0, 5), gp_Dir(0, 0, 1), radius), bore);
  return round.IsNull() ? round : joined(round, over_seam ? bar(1, 7, width) : bar(-7, -1, width), bore);
}

// A bore or boss of radius 4 with a slot or rib of 4 whose walls end just short of it.
TopoDS_Shape flat_end(bool bore) {
  const TopoDS_Shape round = joined(box(), cylinder(gp_Pnt(0, 0, 5), gp_Dir(0, 0, 1), 4.0), bore);
  return round.IsNull() ? round : joined(round, bar(-9, -3.5, 4.0), bore);
}

// The boss of radius 2.6 over the box's edge.
TopoDS_Shape leaning(const TopoDS_Shape& rib) {
  const TopoDS_Shape boss = joined(box(), cylinder(gp_Pnt(10, 0, 5), gp_Dir(1, 0, 1.5), 2.6), false);
  return boss.IsNull() ? boss : joined(boss, rib, false);
}

// The body's offset by this distance, inside where negative, or with `open` the
// body hollowed from its face at Z = 0; null where it is not done.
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
// sampled point of its edges as far from the body's faces as the offset is deep,
// and the body is as it was. `may_fail`: not done is right too. `round`, `walls`:
// whether the round and the walls of the slot or rib have a part in it.
void check_offset(const char* what, double distance, const TopoDS_Shape& body, int faces, double expected,
                  bool may_fail = false, bool round = true, bool walls = false) {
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
  CHECK(may_fail || !result.IsNull());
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
  // The history: the round has its own offset, a cylinder too, and no plane
  // square to Y inside the box, a wall of the slot or rib, has one, but where
  // they are left.
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Cylinder) {
      const NCollection_List<TopoDS_Shape>& made = maker.Generated(f.Current());
      CHECK(made.Extent() == (round ? 1 : 0));
      CHECK(made.IsEmpty() || BRepAdaptor_Surface(TopoDS::Face(made.First())).GetType() == GeomAbs_Cylinder);
    } else if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Y()) > 0.9 &&
               std::abs(surface.Plane().Location().Y()) < 5.0) {
      CHECK(maker.Generated(f.Current()).IsEmpty() != walls);
    }
  }
}

const double kBoxInside = 35.0 * 35.0 * 15.0;
const double kBoxOutside = 45.0 * 45.0 * 25.0;

// What is left of the bore, from 2.5 over its bottom at Z = 5 to 2.5 over the
// box's top, and of the boss, from 2.5 under the top to 2.5 under its own.
double round_left(double radius) { return kPi * (radius - kDeep) * (radius - kDeep) * 15.0; }

// 4.99 is just inside the limit, twice the offset, and at 5.01 a slot 0.01 wide, 1
// deep and 3 long is left. The side the seam is on: the seam ends on the slot's
// floor and runs on to the rim. The slot of 4.99 ends flat at X = -1, where the bore
// of 2.6 is 4.8 wide: the slot's walls do not reach the bore. That of 4 ends flat at
// X = -3.5, just before the bore of 4 is as wide as the slot.
void test_bore_with_a_slot_into_it() {
  for (const double width : {0.5, 2.0}) {
    check_offset("a bore of radius 2.6 with a slot into it", kDeep, upright(true, 2.6, width), 8,
                 kBoxOutside - round_left(2.6));
  }
  check_offset("a bore of radius 4 with a slot of 4.99", kDeep, upright(true, 4.0, 4.99), 8,
               kBoxOutside - round_left(4.0));
  check_offset("a bore of radius 4 with a slot of 5.01", kDeep, upright(true, 4.0, 5.01), 12,
               kBoxOutside - round_left(4.0) - 0.01 * 3.0, false, true, true);
  check_offset("a bore of radius 2.6 with a slot of 4.99", kDeep, upright(true, 2.6, 4.99), 8,
               kBoxOutside - round_left(2.6));
  check_offset("a bore of radius 4 with a slot at its seam", kDeep, upright(true, 4.0, 0.5, true), 8,
               kBoxOutside - round_left(4.0));
  check_offset("a bore of radius 4 with a slot of 4 that ends flat beside it", kDeep, flat_end(true), 8,
               kBoxOutside - round_left(4.0));
}

void test_boss_with_a_rib_at_its_foot() {
  for (const double width : {0.5, 2.0}) {
    check_offset("a boss of radius 2.6 with a rib at its foot", -kDeep, upright(false, 2.6, width), 8,
                 kBoxInside + round_left(2.6));
  }
  check_offset("a boss of radius 4 with a rib of 4.99", -kDeep, upright(false, 4.0, 4.99), 8,
               kBoxInside + round_left(4.0));
  check_offset("a boss of radius 4 with a rib of 4 that ends flat beside it", -kDeep, flat_end(false), 8,
               kBoxInside + round_left(4.0));
}

// It leaves the box's offset through the side at X = 17.5, 7.5 beside where its
// axis begins, and ends 2.5 before its own end. The rib of 2 ends flat before it. A
// rib whose sides are no parallels is not closed so: the boss is there or the offset
// is not done, but never without.
void test_leaning_boss_with_a_rib() {
  const double expected = kBoxInside + kPi * 0.1 * 0.1 * (27.5 - 7.5 * std::sqrt(3.25));
  check_offset("a boss leaning over an edge with a rib", -kDeep, leaning(bar(13, 17, 0.5)), 8, expected);
  check_offset("the same with a rib of 2", -kDeep, leaning(bar(13, 17, 2.0)), 8, expected);
  check_offset("the same with a tapered rib", -kDeep, leaning(wedge()), 8, expected, true);
}

// A boss of radius 4 with a flat 1 from its axis: the offsets of the two touch in a
// line, 1.5 from it. Nothing with a volume is left of the boss, and nothing is lost.
void test_boss_of_which_a_line_is_left() {
  const TopoDS_Shape round = joined(cylinder(gp_Pnt(0, 0, 10), gp_Dir(0, 0, 1), 4.0),
                                    BRepPrimAPI_MakeBox(gp_Pnt(-10, 1, 5), gp_Pnt(10, 21, 55)).Shape(), true);
  CHECK(!round.IsNull());
  if (!round.IsNull()) {
    check_offset("a boss of radius 4 with a flat", -kDeep, joined(box(), round, false), 6, kBoxInside, false, false);
  }
}

// A bore right through the box with a keyway all along it: both rims close. The
// bore is two faces, from its seam to the keyway on each side.
void test_bore_with_a_keyway() {
  const TopoDS_Shape bore = joined(box(), cylinder(gp_Pnt(0, 0, -5), gp_Dir(0, 0, 1), 4.0), true);
  check_offset("a bore of radius 4 with a keyway of 2", kDeep, joined(bore, bar(-7, -1, 2.0, -5.0), true), 8,
               kBoxOutside - kPi * 1.5 * 1.5 * 25.0);
}

// The box hollowed from its bottom, 2.5 thick, the boss a part of the cavity.
void test_hollow_under_a_boss_with_a_rib() {
  std::printf("the box with the boss of radius 4 and a rib at its foot hollowed from below\n");
  const TopoDS_Shape body = upright(false, 4.0, 0.5);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  const double whole = port::volume_of(body);
  BRepOffset_MakeOffset maker;
  const TopoDS_Shape result = offset_by(maker, -kDeep, body, true);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  const double cavity = whole - std::abs(port::volume_of(result));
  const double expected = 35.0 * 35.0 * 17.5 + round_left(4.0);
  std::printf("  the cavity %.4f, expected %.4f\n", cavity, expected);
  CHECK(std::abs(cavity - expected) < 1.0e-3);
}

} // namespace

MITCAD_PORT_TEST("7924", test_bore_with_a_slot_into_it);
MITCAD_PORT_TEST("7924", test_boss_with_a_rib_at_its_foot);
MITCAD_PORT_TEST("7924", test_leaning_boss_with_a_rib);
MITCAD_PORT_TEST("7924", test_boss_of_which_a_line_is_left);
MITCAD_PORT_TEST("7924", test_bore_with_a_keyway);
MITCAD_PORT_TEST("7924", test_hollow_under_a_boss_with_a_rib);
