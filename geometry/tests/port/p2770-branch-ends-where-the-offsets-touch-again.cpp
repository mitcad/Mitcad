// SPDX-License-Identifier: MIT
// Port patch 2770 (mitcad#2770, GitHub mitcad/Mitcad#829): the branch of a
// crease whose faces are tangent at an end ends at another point where the
// offsets touch.
//
// Two cylinders of radius 12.7 along lines of the XY plane, as the reported
// design's pipes: the first 120 long, the second 70.4 long, ending on the
// first's axis, the axes 88 degrees apart; their seams in the XY plane, on
// the sides facing each other (as MitCad's pipes); fused, faces merged. The
// cylinders touch at two points of their intersection, 12.7 above and below
// the end of the second's axis; the crease is two half ellipses between
// them, cut where the seams meet it. The thick solid with the three end caps
// removed, 2 mm inside, Sharp (the intersection join), as MitCad's Shell
// calls it (tolerance 1e-6): before, not done (for each crease edge the
// branch kept at its tangent end ran on through the other point where the
// offsets touch and took in two edges of the other ellipse, outside the
// wall). With the second cylinder of radius 12.573 (the reporter's control:
// one closed crease, no tangency) it was done before and is now.
// Expected: one valid solid, its volume the body's less the bore (the same
// cylinders of radius 2 mm smaller, fused), a point 1 mm under the outside
// above the junction in the solid, one 3 mm under it not.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

// The reported sketch's lines: the first cylinder from a to b, the second
// from c to d, d on the line from a to b.
const gp_Pnt kA(-25.90136263869708, -48.18697185973326, 0.0);
const gp_Pnt kB(50.674343499648, 44.227877227911804, 0.0);
const gp_Pnt kC(68.77622115599087, -44.256958947500934, 0.0);
const gp_Pnt kD(16.09684492836695, 2.4982677546394996, 0.0);

constexpr double kRadius = 12.7;
constexpr double kWall = 2.0;

// A cylinder of radius r from `from` to `to`, its seam along the line
// crossed with +z.
TopoDS_Shape cylinder(const gp_Pnt& from, const gp_Pnt& to, double r) {
  const gp_Dir along(gp_Vec(from, to));
  const gp_Dir seam = along.Crossed(gp_Dir(0, 0, 1));
  return BRepPrimAPI_MakeCylinder(gp_Ax2(from, along, seam), r, from.Distance(to)).Shape();
}

// The two cylinders fused, faces merged; null where the fuse fails.
TopoDS_Shape joined(double r1, double r2) {
  BRepAlgoAPI_Fuse fuse(cylinder(kA, kB, r1), cylinder(kC, kD, r2));
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  return unify.Shape();
}

void check_wall(const char* label, double r2) {
  const TopoDS_Shape body = joined(kRadius, r2);
  CHECK(port::valid(body));
  const TopoDS_Shape bore = joined(kRadius - kWall, r2 - kWall);
  CHECK(port::valid(bore));
  if (body.IsNull() || bore.IsNull()) {
    return;
  }
  NCollection_List<TopoDS_Shape> open;
  for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(faces.Current())).GetType() == GeomAbs_Plane) {
      open.Append(faces.Current());
    }
  }
  CHECK(open.Extent() == 3);
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, open, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection,
                               false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the thick solid raised '%s'\n", label, failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s: the thick solid not done: error %d\n", label,
                 static_cast<int>(maker.MakeOffset().Error()));
    return;
  }
  const TopoDS_Shape result = maker.Shape();
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  const double v = port::volume_of(result);
  const double expected = port::volume_of(body) - port::volume_of(bore);
  if (std::abs(v - expected) > 1e-5 * expected) {
    std::fprintf(stderr, "%s: %.4f mm3, expected %.4f\n", label, v, expected);
  }
  CHECK(std::abs(v - expected) <= 1e-5 * expected);
  // Above and below the junction, where the cylinders touch: in the wall
  // 1 mm under the outside, in the bore 3 mm under it.
  for (const double sign : {1.0, -1.0}) {
    BRepClass3d_SolidClassifier in(result, gp_Pnt(kD.X(), kD.Y(), sign * (kRadius - 1.0)), 1e-7);
    CHECK(in.State() == TopAbs_IN);
    BRepClass3d_SolidClassifier out(result, gp_Pnt(kD.X(), kD.Y(), sign * (kRadius - 3.0)), 1e-7);
    CHECK(out.State() == TopAbs_OUT);
  }
}

void test_equal_cylinders_joined_sharp_inside() { check_wall("equal radii", kRadius); }

void test_smaller_branch_joined_sharp_inside() { check_wall("smaller branch", 12.573); }

} // namespace

MITCAD_PORT_TEST("2770", test_equal_cylinders_joined_sharp_inside);
MITCAD_PORT_TEST("2770", test_smaller_branch_joined_sharp_inside);
