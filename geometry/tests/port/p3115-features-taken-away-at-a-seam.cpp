// SPDX-License-Identifier: MIT
// Port patch 3115: bodies whose feature, taken away, had crossed the seam
// (mitcad#3115).
//
// 1. ShapeUpgrade_UnifySameDomain merges a closed chain of arcs of one circle
// on that circle. A cylinder of radius 20 by 60 joined with a 4.8 mm square pad, 4.8 high, on
// its top, turned 45 degrees, its corner 1e-5 past the top rim at the
// cylinder's seam; the pad's faces taken away with BRepAlgoAPI_Defeaturing.
// Its last step merges the rim's pieces (the long arc and two arcs of 1e-5
// either side of the seam vertex) into one closed edge from the seam. Without
// the patch the merged edge lay on a circle through three points of the first
// 1e-5 piece: the body's tolerance rose from 1e-7 to 0.229, and cutting the
// plain cylinder out of the pad's body gave the whole body instead of the pad.
// With it the plain body keeps 1e-7 and the cut gives the pad. The same with
// a cone frustum (3 to 0.5 by 1000) with three holes in its top and a 0.12
// pad 1e-6 past its rim: the cuts give the pad and the holes. The holes are
// one cylinder's located copies cut together, as MitCad cuts a pattern: its
// body of this design failed without the patch (a tolerance of 4.4e-4 and
// the whole body as the holes' region; the OCCT lab's case
// 3115-stress-bodies-features-taken-away has it). (Cut one after another,
// as cylinders of their own, the cone held without the patch too; for the
// copies that is still to be shown.)
//
// 2. The draft places a vertex that only joins two pieces of one edge at the
// height it had along the pull direction. A cone frustum (1000 to 400 by
// 2000) with a blind hole of 96, 400 deep, breaking out 1e-5 past its top rim
// at the seam; the hole taken away (Defeaturing keeps the input's vertex
// where the hole's wall met the seam, 3.3e-5 below the rim) and the side
// drafted 3 degrees about z = 0. Without the patch that vertex went to the
// tilted seam's nearest point, 26 mm past the rim's own vertex, and the
// draft failed ("Impossible edge recomputation"); with it the drafted body
// is valid, of the drafted frustum's volume.

#include <cmath>
#include <functional>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopLoc_Location.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// A join as MitCad makes it: the fuse, its faces of one surface merged.
TopoDS_Shape joined(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse fuse(a, b);
  CHECK(fuse.IsDone());
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape(), true, true, false);
  unify.Build();
  return unify.Shape();
}

TopoDS_Shape cut(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Cut boolean(a, b);
  CHECK(boolean.IsDone());
  return boolean.Shape();
}

// The body less all the tools at once.
TopoDS_Shape cut_together(const TopoDS_Shape& body, const NCollection_List<TopoDS_Shape>& tools) {
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(body);
  BRepAlgoAPI_Cut boolean;
  boolean.SetArguments(arguments);
  boolean.SetTools(tools);
  boolean.Build();
  CHECK(boolean.IsDone());
  return boolean.Shape();
}

// A square pad of side `size`, `size` high, at height z, turned 45 degrees
// about the vertical axis, its corner toward +X at x = `corner`.
TopoDS_Shape turned_pad(double corner, double z, double size) {
  const double centre = corner - size / std::sqrt(2.0);
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(centre - 0.5 * size, -0.5 * size, z), size, size, size).Shape();
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(centre, 0, z), gp::DZ()), 0.25 * test::kPi);
  return BRepBuilderAPI_Transform(box, turn, true).Shape();
}

// The body with the faces above `top` (and those of no area in its plane, and
// those `also` takes) taken away; a null shape when Defeaturing fails.
TopoDS_Shape without_features(const TopoDS_Shape& body, double top,
                              const std::function<bool(const Bnd_Box&)>& also) {
  BRepAlgoAPI_Defeaturing remover;
  remover.SetShape(body);
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    const bool above = z1 > top + 1e-3;
    const bool sliver = z0 > top - 1e-3 && port::area_of(f.Current()) < 1e-6 * top;
    if (above || sliver || also(box)) {
      remover.AddFaceToRemove(f.Current());
    }
  }
  remover.SetRunParallel(false);
  remover.Build();
  CHECK(remover.IsDone() && !remover.HasErrors());
  return remover.IsDone() ? remover.Shape() : TopoDS_Shape();
}

void test_pad_over_a_cylinder_rim_at_the_seam() {
  const TopoDS_Shape body =
      joined(BRepPrimAPI_MakeCylinder(20.0, 60.0).Shape(), turned_pad(20.00001, 60.0, 4.8));
  const TopoDS_Shape plain = without_features(body, 60.0, [](const Bnd_Box&) { return false; });
  CHECK(port::valid(plain));
  CHECK(port::max_tolerance(plain) < 1e-6);
  CHECK(port::count_of(plain, TopAbs_FACE) == 3);
  CHECK_NEAR(port::volume_of(plain), test::kPi * 20.0 * 20.0 * 60.0);
  CHECK_NEAR_TOL(port::volume_of(cut(body, plain)), 4.8 * 4.8 * 4.8, 1e-6);
}

void test_pad_and_holes_over_a_cone_rim_at_the_seam() {
  TopoDS_Shape body = BRepPrimAPI_MakeCone(3.0, 0.5, 1000.0).Shape();
  const TopoDS_Shape hole =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-0.4, 0.0, 999.6), gp::DZ()), 0.05, 16.0).Shape();
  NCollection_List<TopoDS_Shape> holes;
  for (const double y : {-0.15, 0.0, 0.15}) {
    gp_Trsf place;
    place.SetTranslation(gp_Vec(0.0, y, 0.0));
    holes.Append(hole.Moved(TopLoc_Location(place)));
  }
  body = cut_together(body, holes);
  body = joined(body, turned_pad(0.500001, 1000.0, 0.12));
  // The holes' walls and floors: the faces at x < -0.3 below the top.
  const TopoDS_Shape plain = without_features(body, 1000.0, [](const Bnd_Box& box) {
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    return x1 < -0.3 && z0 > 999.5;
  });
  CHECK(port::valid(plain));
  CHECK(port::max_tolerance(plain) < 1e-6);
  CHECK(port::count_of(plain, TopAbs_FACE) == 3);
  CHECK_NEAR_TOL(port::volume_of(cut(body, plain)), 0.12 * 0.12 * 0.12, 1e-6);
  CHECK_NEAR_TOL(port::volume_of(cut(plain, body)), 3.0 * test::kPi * 0.05 * 0.05 * 0.4, 1e-6);
}

void test_cone_drafted_where_a_hole_crossed_its_seam() {
  TopoDS_Shape body = BRepPrimAPI_MakeCone(1000.0, 400.0, 2000.0).Shape();
  body = cut(body, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(352.00001, 0, 1600), gp::DZ()), 48.0, 800.0).Shape());
  ShapeUpgrade_UnifySameDomain unify(body, true, true, false);
  unify.Build();
  body = unify.Shape();
  // The hole's wall and floor: the faces at x > 300 between z = 1600 and the
  // top.
  const TopoDS_Shape plain = without_features(body, 2000.0, [](const Bnd_Box& box) {
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    return x0 > 300.0 && z0 > 1599.0 && z1 < 2000.001;
  });
  CHECK(port::valid(plain));
  CHECK(port::count_of(plain, TopAbs_FACE) == 3);
  // The side: the face that is neither the top nor the bottom.
  TopoDS_Face side;
  for (TopExp_Explorer f(plain, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z1 - z0 > 1.0) {
      side = TopoDS::Face(f.Current());
    }
  }
  CHECK(!side.IsNull());
  if (side.IsNull()) {
    return;
  }
  BRepOffsetAPI_DraftAngle draft(plain);
  draft.Add(side, gp::DZ(), 3.0 * test::kPi / 180.0, gp_Pln(gp::Origin(), gp::DZ()));
  CHECK(draft.AddDone());
  const TopoDS_Shape drafted = port::built(draft, "draft");
  CHECK(port::valid(drafted));
  if (port::valid(drafted)) {
    const double top = 1000.0 - 2000.0 * std::tan(3.0 * test::kPi / 180.0);
    const double frustum = test::kPi * 2000.0 / 3.0 * (1000.0 * 1000.0 + 1000.0 * top + top * top);
    CHECK_NEAR_TOL(port::volume_of(drafted), frustum, 1e-6);
  }
}

} // namespace

MITCAD_PORT_TEST("3115", test_pad_over_a_cylinder_rim_at_the_seam);
MITCAD_PORT_TEST("3115", test_pad_and_holes_over_a_cone_rim_at_the_seam);
MITCAD_PORT_TEST("3115", test_cone_drafted_where_a_hole_crossed_its_seam);
