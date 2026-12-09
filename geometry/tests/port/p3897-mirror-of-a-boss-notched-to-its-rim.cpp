// SPDX-License-Identifier: MIT
// Port patch 3897: a copy of a shape under a transform that turns faces over
// (a mirror) takes the edges of each face's wires in the reverse order, so
// the copy's wires are walked as the original's are (mitcad#3897).
//
// With OCCT alone, a block (x 5 to 16, y -7.5 to 0, z -3 to 3) with a boss
// below it, a circle of radius 1.425 about (12, y, 0) starting at -z,
// extruded from the block's bottom face 1.5 down (y -7.5 to -9), the two
// joined, notched by the plane through (13.425, -7.5, 0) with the normal
// (0.538, -0.843, 0), and the faces of one surface merged (as MitCad's
// joins merge them): the plane's ellipse on the boss's cylinder meets the
// boss's rim at one point, tangent to it there. The boss's side is then one
// face whose wire passes that point twice and goes up and down its seam:
// two loops touching at that point and, across the seam, at the seam's top
// vertex, as the boss of a reported chain link is.
// - the body mirrored in each axis plane (its geometry copied, as Mirror
//   copies a body) is valid, and joined with its mirror image in y = 0 the
//   two make one valid solid of twice the volume. Before the patch each
//   mirror image was not valid (BRepCheck_UnorientableShape on the boss's
//   face, BRepCheck_NotClosed on its wire): the face turned over walks its
//   wire from the other end of its first edge, at the touching point turns
//   into the notch's loop and closes it on the seam, where only the seam's
//   other side, a whole period away, is left (the checker's walk and
//   BRepTools_WireExplorer both). The join with the mirror image kept the
//   faulty face (a reported design's join of its link with its mirror image
//   fell back).
// (The OCCT lab's case 3897-mirror-of-a-boss-notched-to-its-rim: the same.)

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kBoss = 1.425; // the boss's radius

// The block with the boss, notched by the plane that meets the boss's rim,
// the faces of one surface merged (as MitCad's joins merge them).
TopoDS_Shape link() {
  const gp_Circ rim(gp_Ax2(gp_Pnt(12.0, -7.5, 0.0), gp_Dir(0.0, 1.0, 0.0), gp_Dir(0.0, 0.0, -1.0)), kBoss);
  const TopoDS_Wire wire = BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(rim).Edge()).Wire();
  const TopoDS_Face disc = BRepBuilderAPI_MakeFace(wire, true).Face();
  const TopoDS_Shape boss = BRepPrimAPI_MakePrism(disc, gp_Vec(0.0, -1.5, 0.0)).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(5.0, -7.5, -3.0), 11.0, 7.5, 6.0).Shape();
  BRepAlgoAPI_Fuse joined(block, boss);
  CHECK(joined.IsDone());
  if (!joined.IsDone()) {
    return TopoDS_Shape();
  }
  const gp_Pln plane(gp_Pnt(13.425, -7.5, 0.0), gp_Dir(0.53803545292186494, -0.84292220957758834, 0.0));
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(plane, -100.0, 100.0, -100.0, 100.0).Face();
  const TopoDS_Shape beyond = BRepPrimAPI_MakeHalfSpace(face, gp_Pnt(16.1, -11.7, 0.0)).Solid();
  BRepAlgoAPI_Cut notched(joined.Shape(), beyond);
  CHECK(notched.IsDone());
  if (!notched.IsDone()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(notched.Shape(), true, true, false);
  unify.Build();
  return unify.Shape();
}

// The faces of a shape on a cylinder of radius r.
int cylinders_of_radius(const TopoDS_Shape& shape, double r) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const occ::handle<Geom_CylindricalSurface> cylinder =
        occ::down_cast<Geom_CylindricalSurface>(BRep_Tool::Surface(TopoDS::Face(it.Current())));
    if (!cylinder.IsNull() && std::abs(cylinder->Radius() - r) < 1e-9) {
      ++count;
    }
  }
  return count;
}

// The shape mirrored in the plane through the origin with the normal n, its
// geometry copied.
TopoDS_Shape mirrored(const TopoDS_Shape& shape, const gp_Dir& n) {
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), n));
  return BRepBuilderAPI_Transform(shape, mirror, true).Shape();
}

void test_mirror_of_a_boss_notched_to_its_rim_is_valid() {
  const TopoDS_Shape body = link();
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_SOLID) == 1);
  // The boss's side is one face: its wire passes the rim's notched point
  // twice.
  CHECK(cylinders_of_radius(body, kBoss) == 1);
  const double volume = port::volume_of(body);
  const struct {
    const char* plane;
    gp_Dir normal;
  } planes[] = {{"y = 0", gp_Dir(0.0, 1.0, 0.0)}, {"x = 0", gp_Dir(1.0, 0.0, 0.0)}, {"z = 0", gp_Dir(0.0, 0.0, 1.0)}};
  for (const auto& p : planes) {
    const TopoDS_Shape image = mirrored(body, p.normal);
    const bool ok = port::valid(image);
    std::printf("mirrored in %s: %s, volume %.6f (the body's %.6f)\n", p.plane, ok ? "valid" : "not valid",
                port::volume_of(image), volume);
    CHECK(ok);
    CHECK(test::near(port::volume_of(image), volume, 1e-6));
  }
  BRepAlgoAPI_Fuse both(body, mirrored(body, gp_Dir(0.0, 1.0, 0.0)));
  CHECK(both.IsDone());
  if (!both.IsDone()) {
    return;
  }
  const bool ok = port::valid(both.Shape());
  std::printf("joined with its mirror image: %s, %d solid(s), volume %.6f\n", ok ? "valid" : "not valid",
              port::count_of(both.Shape(), TopAbs_SOLID), port::volume_of(both.Shape()));
  CHECK(ok);
  CHECK(port::count_of(both.Shape(), TopAbs_SOLID) == 1);
  CHECK(test::near(port::volume_of(both.Shape()), 2.0 * volume, 1e-6));
}

} // namespace

MITCAD_PORT_TEST("3897", test_mirror_of_a_boss_notched_to_its_rim_is_valid);
