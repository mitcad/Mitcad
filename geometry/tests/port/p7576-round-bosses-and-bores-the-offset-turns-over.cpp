// SPDX-License-Identifier: MIT
// Port patch 7576 (mitcad#7576, follow-up of mitcad#7515): sharp offsets of a
// box with a round boss or bore whose radius is less than the offset is deep.
// Nothing of such a boss is that deep in the body, and nothing of such a bore
// that far from it: its wall has no offset, and the face it stands on none of
// its hole.
//
// Without the patch the wall is in the offset turned over, a cylinder of 0.1:
// done and valid, with edges 2.3 from the body instead of 2.5.
//
// Expected: the offset of the box alone, one valid closed shell of six planes,
// and with a radius just over the offset the boss as before. All with sharp
// joins (BRepOffset_MakeOffset, Skin, tolerance 1e-6), as MitCad's Shell builds
// its cavity; the hollowed box is the other caller (MakeThickSolid).
//
// Every offset has a body of its own: the offset writes into its input.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_JoinType.hxx>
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

// 40 x 40 x 20, its bottom at Z = 0.
TopoDS_Shape box() { return BRepPrimAPI_MakeBox(gp_Pnt(-20, -20, 0), gp_Pnt(20, 20, 20)).Shape(); }

TopoDS_Shape solid_of(const TopoDS_Shape& shape) {
  const TopExp_Explorer solids(shape, TopAbs_SOLID);
  return solids.More() ? solids.Current() : TopoDS_Shape();
}

TopoDS_Shape with_boss(const gp_Pnt& from, const gp_Dir& along, double radius) {
  BRepAlgoAPI_Fuse fuse(box(), BRepPrimAPI_MakeCylinder(gp_Ax2(from, along), radius, 30.0).Shape());
  return fuse.IsDone() ? solid_of(fuse.Shape()) : TopoDS_Shape();
}

TopoDS_Shape with_bore(double radius) {
  BRepAlgoAPI_Cut cut(box(), BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -10), gp_Dir(0, 0, 1)), radius, 40.0).Shape());
  return cut.IsDone() ? solid_of(cut.Shape()) : TopoDS_Shape();
}

TopoDS_Shape with_ball(double radius) {
  BRepAlgoAPI_Fuse fuse(box(), BRepPrimAPI_MakeSphere(gp_Pnt(0, 0, 20), radius).Shape());
  return fuse.IsDone() ? solid_of(fuse.Shape()) : TopoDS_Shape();
}

// The boss of radius 2.4 up to Z = 40 with a hole of radius 1 down to `bottom`.
TopoDS_Shape with_holed_boss(double bottom) {
  const TopoDS_Shape boss = with_boss(gp_Pnt(0, 0, 10), gp_Dir(0, 0, 1), 2.4);
  if (boss.IsNull()) {
    return boss;
  }
  BRepAlgoAPI_Cut cut(boss, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, bottom), gp_Dir(0, 0, 1)), 1.0, 60.0).Shape());
  return cut.IsDone() ? solid_of(cut.Shape()) : TopoDS_Shape();
}

// A bore of radius 2.4 down to Z = 8 with a pin of radius 1 in it up to `top`.
TopoDS_Shape with_pin_in_bore(double top) {
  BRepAlgoAPI_Cut cut(box(), BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 8), gp_Dir(0, 0, 1)), 2.4, 40.0).Shape());
  if (!cut.IsDone()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Fuse fuse(cut.Shape(),
                        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 4), gp_Dir(0, 0, 1)), 1.0, top - 4.0).Shape());
  return fuse.IsDone() ? solid_of(fuse.Shape()) : TopoDS_Shape();
}

// The body's offset by this distance, inside where negative, or with `open`
// the body hollowed from its face at Z = 0; null where it is not done.
TopoDS_Shape offset_by(double distance, const TopoDS_Shape& body, bool open = false) {
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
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

// The offset is one valid closed shell of this many faces and this volume, and
// inside every sampled point of its edges lies that deep in the body.
void check_offset(const char* what, double distance, const TopoDS_Shape& body, int faces, double expected) {
  std::printf("%s\n", what);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  const TopExp_Explorer sides(body, TopAbs_SHELL);
  const TopoDS_Shape result = offset_by(distance, body);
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
}

const double kInside = 35.0 * 35.0 * 15.0;

void test_boss_thinner_than_twice_the_offset() {
  check_offset("a boss of radius 2.4 on the top, 2.5 inside", -2.5, with_boss(gp_Pnt(0, 0, 10), gp_Dir(0, 0, 1), 2.4),
               6, kInside);
  // The top's edge there is in two pieces, one on each side of the boss.
  check_offset("the same across the edge between the top and a side", -2.5,
               with_boss(gp_Pnt(15, 0, 15), gp_Dir(1, 0, 1), 2.4), 6, kInside);
  check_offset("a ball of radius 2.4 half in the top", -2.5, with_ball(2.4), 6, kInside);
}

void test_bore_thinner_than_twice_the_offset() {
  check_offset("a bore of radius 2.4, 2.5 outside", 2.5, with_bore(2.4), 6, 45.0 * 45.0 * 25.0);
}

// The boss's offset is there: a pin of radius 0.1 from the top's offset at 17.5
// to 2.5 below the boss's end at 40.
void test_boss_just_thicker_than_twice_the_offset() {
  check_offset("a boss of radius 2.6 on the top, 2.5 inside", -2.5, with_boss(gp_Pnt(0, 0, 10), gp_Dir(0, 0, 1), 2.6),
               8, kInside + kPi * 0.1 * 0.1 * 20.0);
}

// The box hollowed from its bottom, 2.5 thick, under the boss: the cavity of
// the box alone, 35 x 35 x 17.5, and the boss massive.
void test_hollow_under_a_boss() {
  std::printf("the box with the boss of radius 2.4 hollowed from below\n");
  const TopoDS_Shape body = with_boss(gp_Pnt(0, 0, 10), gp_Dir(0, 0, 1), 2.4);
  CHECK(!body.IsNull());
  const double whole = body.IsNull() ? 0.0 : port::volume_of(body);
  const TopoDS_Shape result = body.IsNull() ? body : offset_by(-2.5, body, true);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  const double volume = std::abs(port::volume_of(result));
  std::printf("  the volume %.4f of %.4f\n", volume, whole);
  CHECK(std::abs(volume - (whole - 35.0 * 35.0 * 17.5)) < 1.0e-3);
}

void check_not_done(const char* what, double distance, const TopoDS_Shape& body) {
  std::printf("%s\n", what);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  CHECK(offset_by(distance, body).IsNull());
}

// A hole through the boss into the box, or a pin out of the bore, bounds the
// offset past the boss's or the bore's foot: the box's offset alone would run
// through it (or, with the hole down to 19, 1.5 below it). Not done, never that.
void test_hole_and_pin_past_the_foot() {
  check_not_done("the boss with a hole down to 5, 2.5 inside", -2.5, with_holed_boss(5.0));
  check_not_done("the boss with a hole down to 19, 2.5 inside", -2.5, with_holed_boss(19.0));
  check_not_done("the blind bore with a pin up to 30, 2.5 outside", 2.5, with_pin_in_bore(30.0));
}

// Not past the foot they go with the boss and the bore.
void test_hole_and_pin_within() {
  check_offset("the boss with a hole down to 25, 2.5 inside", -2.5, with_holed_boss(25.0), 6, kInside);
  check_offset("the blind bore with a pin up to 15, 2.5 outside", 2.5, with_pin_in_bore(15.0), 6, 45.0 * 45.0 * 25.0);
}

} // namespace

MITCAD_PORT_TEST("7576", test_boss_thinner_than_twice_the_offset);
MITCAD_PORT_TEST("7576", test_bore_thinner_than_twice_the_offset);
MITCAD_PORT_TEST("7576", test_boss_just_thicker_than_twice_the_offset);
MITCAD_PORT_TEST("7576", test_hollow_under_a_boss);
MITCAD_PORT_TEST("7576", test_hole_and_pin_past_the_foot);
MITCAD_PORT_TEST("7576", test_hole_and_pin_within);
