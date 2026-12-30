// SPDX-License-Identifier: MIT
// Port patch 7801 (mitcad#7801, follow-up of mitcad#7734): sharp offsets of a box
// with a round bore (outside) or a round boss (inside) across a corner of three
// planes, thinner than twice the offset.
//
// Without the patch both are not done: a round the offset turns over was left out
// only where the edges on both sides of its gap in a face lie between the same two
// faces (patch 7576), and at a corner they go to one of the two others each.
//
// Expected: nothing of the round is left. The offset is that of the body without
// it, the three planes' offsets meeting in their corner: one valid closed shell,
// its volume to the last digits, every point of its edges as far from the body as
// the offset is deep. All with sharp joins (BRepOffset_MakeOffset, Skin, tolerance
// 1e-6), as MitCad's Shell builds its cavity; the hollowed box is the other caller
// (MakeThickSolid).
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
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_JoinType.hxx>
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

// Along the diagonal of the corner of the box at X = 20, Y = -20, Z = 20.
TopoDS_Shape across_the_corner(double radius, double length) {
  return cylinder(gp_Pnt(10, -10, 10), gp_Dir(1, -1, 1), radius, length);
}

// The same at the end of the crease between the step's floor and its wall, where
// that meets the side at X = 20: one of the corner's three creases is concave.
TopoDS_Shape at_the_foot_of_the_wall(double radius, double length) {
  return cylinder(gp_Pnt(10, 15, 10), gp_Dir(1, -1, 1), radius, length);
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
  // The body is as it was.
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_EDGE) == before);
}

const double kBoxOutside = 45.0 * 45.0 * 25.0;
const double kBoxInside = 35.0 * 35.0 * 15.0;

void test_bore_across_a_corner() {
  check_offset("a bore of radius 2.4 across a corner, 2.5 outside", 2.5, cut(box(), across_the_corner(2.4, 40.0)), 6,
               kBoxOutside);
}

void test_boss_across_a_corner() {
  check_offset("a boss of radius 2.4 across a corner, 2.5 inside", -2.5, fused(box(), across_the_corner(2.4, 25.0)), 6,
               kBoxInside);
}

void test_where_a_wall_meets_a_side() {
  check_offset("a bore of radius 2.4 at the end of a wall's foot, 2.5 outside", 2.5,
               cut(step(), at_the_foot_of_the_wall(2.4, 40.0)), 8, kBoxOutside + 45.0 * 20.0 * 20.0);
  check_offset("a boss of radius 2.4 there, 2.5 inside", -2.5, fused(step(), at_the_foot_of_the_wall(2.4, 25.0)), 8,
               kBoxInside + 35.0 * 10.0 * 20.0);
}

// A hole of radius 0.5 through the boss into the box bounds the offset too, and the
// box's offset alone would run through it: not done, as without the patch.
void test_boss_with_a_hole_into_the_body() {
  std::printf("the boss with a hole down into the box, 2.5 inside\n");
  const TopoDS_Shape body = cut(fused(box(), across_the_corner(2.4, 25.0)),
                                cylinder(gp_Pnt(0, 0, 0), gp_Dir(1, -1, 1), 0.5, 80.0));
  CHECK(!body.IsNull());
  if (!body.IsNull()) {
    BRepOffset_MakeOffset maker;
    CHECK(offset_by(maker, -2.5, body).IsNull());
  }
}

// The box hollowed from its bottom, 2.5 thick: the boss is massive.
void test_hollow_under_a_boss_on_a_corner() {
  std::printf("the box with the boss of radius 2.4 hollowed from below\n");
  const TopoDS_Shape body = fused(box(), across_the_corner(2.4, 25.0));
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
  const double expected = 35.0 * 35.0 * 17.5;
  std::printf("  the cavity %.4f, expected %.4f\n", cavity, expected);
  CHECK(std::abs(cavity - expected) < 1.0e-3);
}

} // namespace

MITCAD_PORT_TEST("7801", test_bore_across_a_corner);
MITCAD_PORT_TEST("7801", test_boss_across_a_corner);
MITCAD_PORT_TEST("7801", test_where_a_wall_meets_a_side);
MITCAD_PORT_TEST("7801", test_boss_with_a_hole_into_the_body);
MITCAD_PORT_TEST("7801", test_hollow_under_a_boss_on_a_corner);
