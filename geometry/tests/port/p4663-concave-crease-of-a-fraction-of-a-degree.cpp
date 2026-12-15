// SPDX-License-Identifier: MIT
// Port patch 4663 (mitcad#4663, follow-up of mitcad#4597; the stress item
// S6733): the offset inside of a solid with no face removed (the cavity of a
// closed shell) whose faces meet at a concave crease of a fraction of a
// degree. A cone frustum about Z, 6 across at Z = 0 and 1 across at the top,
// H tall, with a boss 1 across and 0.5 tall on its whole top face: the
// boss's side meets the cone's side at a concave crease of the cone's
// half-angle, atan(2.5 / H) (0.143 degrees for H = 1000).
//
// The edge analysis takes faces whose normals agree within a tenth of a
// radian along their edge for tangent, and their offsets share one image of
// the edge and of its vertex: the boss's offset made the vertex at its own
// offset of it, and the cone's offset took it, though its own offset of the
// vertex lay the wall times the sine of the crease's angle away (0.15
// micrometres for w = 0.06) and the vertex's tolerance covered only the
// offsets' distance across (1.9e-7 mm). The loop builder joins edge ends
// within a hundred times the vertex's tolerance: the cone's offset seam
// (ending at the shared vertex) and its image of the crease (at its own
// offset of the vertex) were not joined, the cone's offset got no face, and
// the offset was not done. Creases under about 1.15 degrees failed so. The
// patch widens such a shared vertex's tolerance to its distance from the
// later face's own offset of it.
//
// The bodies (the offset: BRepOffset_MakeOffset, Skin, tolerance 1e-6,
// sharp joins, no complete intersection, as MitCad's Shell builds its
// cavity), each offset inside by a wall w:
// - H = 1000, w = 0.06 (the stress item), 0.006 and 0.2;
// - H = 200 (0.72 degrees), w = 0.06;
// - H = 100 (a crease of 1.43 degrees), w = 0.06, done before the patch too,
//   kept as a guard.
// Each: done, one closed shell, valid as a solid, the 4 faces of the body,
// its volume that of the offset body (the cone frustum from Z = w whose
// radius is the cone's less w / cos(half-angle), up to where it meets the
// boss's cylinder of radius 0.5 - w, and that cylinder up to H + 0.5 - w).
// Before the patch none of the three with H = 1000 nor the one with H = 200
// was done.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// The cone H tall with the flush boss; null where the fuse fails.
TopoDS_Shape cone_with_boss(double height) {
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 3.0, 0.5, height).Shape();
  const TopoDS_Shape boss = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, height), gp_Dir(0, 0, 1)), 0.5, 0.5).Shape();
  BRepAlgoAPI_Fuse fuse(cone, boss);
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return TopoDS_Shape();
  }
  // The bottom, the cone's side, the boss's side and its top.
  CHECK(port::count_of(fuse.Shape(), TopAbs_FACE) == 4);
  return fuse.Shape();
}

// The offset `wall` inside with no face removed, as a solid; null where it
// is not done.
TopoDS_Shape cavity(const TopoDS_Shape& body, double wall) {
  if (body.IsNull()) {
    return TopoDS_Shape();
  }
  TopoDS_Shape shape;
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(body, -wall, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape();
    if (!maker.IsDone()) {
      std::printf("the offset is not done (error %d)\n", static_cast<int>(maker.Error()));
      return TopoDS_Shape();
    }
    shape = maker.Shape();
  } catch (const Standard_Failure& failure) {
    std::printf("the offset raised: %s\n", failure.what());
    return TopoDS_Shape();
  }
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  int shells = 0;
  for (TopExp_Explorer it(shape, TopAbs_SHELL); it.More(); it.Next()) {
    builder.Add(solid, it.Current());
    ++shells;
  }
  CHECK(shells == 1);
  return shells == 1 ? TopoDS_Shape(solid) : TopoDS_Shape();
}

// The volume of the body H tall offset `wall` inside (see the header).
double offset_volume(double height, double wall) {
  const double pi = std::acos(-1.0);
  const double slope = 2.5 / height;
  const double inset = wall * std::sqrt(1.0 + slope * slope);
  const double foot = 3.0 - slope * wall - inset;
  const double boss = 0.5 - wall;
  const double crease = (3.0 - inset - boss) / slope;
  const double frustum = pi / 3.0 * (crease - wall) * (foot * foot + foot * boss + boss * boss);
  return frustum + pi * boss * boss * (height + 0.5 - wall - crease);
}

void check_cavity(double height, double wall) {
  std::printf("the cone %g tall, the wall %g\n", height, wall);
  const TopoDS_Shape inside = cavity(cone_with_boss(height), wall);
  CHECK(!inside.IsNull());
  if (inside.IsNull()) {
    return;
  }
  CHECK(port::valid(inside));
  CHECK(port::count_of(inside, TopAbs_FACE) == 4);
  const double volume = port::volume_of(inside);
  const double expected = offset_volume(height, wall);
  std::printf("  the volume %.6f, expected %.6f\n", volume, expected);
  CHECK(std::abs(volume - expected) < 1.0e-5 * expected);
}

void test_flush_boss_wall_of_the_stress_item() {
  check_cavity(1000.0, 0.06);
}

void test_flush_boss_thin_wall() {
  check_cavity(1000.0, 0.006);
}

void test_flush_boss_thick_wall() {
  check_cavity(1000.0, 0.2);
}

void test_flush_boss_on_a_cone_200_tall() {
  check_cavity(200.0, 0.06);
}

void test_flush_boss_on_a_shorter_cone() {
  check_cavity(100.0, 0.06);
}

} // namespace

MITCAD_PORT_TEST("4663", test_flush_boss_wall_of_the_stress_item);
MITCAD_PORT_TEST("4663", test_flush_boss_thin_wall);
MITCAD_PORT_TEST("4663", test_flush_boss_thick_wall);
MITCAD_PORT_TEST("4663", test_flush_boss_on_a_cone_200_tall);
MITCAD_PORT_TEST("4663", test_flush_boss_on_a_shorter_cone);
