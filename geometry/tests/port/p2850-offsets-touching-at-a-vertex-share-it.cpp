// SPDX-License-Identifier: MIT
// Port patch 2850 (mitcad#2850, follow-up of mitcad#2770, GitHub
// mitcad/Mitcad#829): where the offsets of the faces round a vertex meet in
// one point, the offset faces share their vertex there, and a rounding tube
// along a crease edge ending at it closes in a degenerated edge.
//
// The cylinders of port test 2770: radius 12.7 along lines of the XY plane,
// as the reported design's pipes, the second ending on the first's axis, the
// axes 88 degrees apart, fused and their faces merged. The cylinders touch at
// two points of their intersection, 12.7 above and below the end of the
// second's axis, and their offsets touch at the offsets of those points: each
// rounding tube along the crease ends there in a point. The thick solid with
// the three end caps removed, 2 mm inside, Rounded (the arc join), as
// MitCad's Shell calls it (tolerance 1e-6): before, not done (each offset
// face made its own vertex at that point, so each tube ended in an edge of
// no length on no other face, and the offset shell was left open). The
// seams in the plane of the axes on the sides facing each other (as MitCad's
// pipes) and through the touching points; the second cylinder of radius
// 12.573 (no touching point; done before and now).
// Expected: one valid solid; its volume less than the Sharp wall's (the body
// less the same cylinders 2 mm smaller in radius, fused: the rounding takes
// the inside corner along the crease away) by less than 1 mm3 per mm of the
// crease; the inside of the wall 2 mm from the outside; a point 1 mm under
// the outside above and below the junction in the solid, one 3 mm under it
// not.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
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
// crossed with +z (`beside`), or along +z.
TopoDS_Shape cylinder(const gp_Pnt& from, const gp_Pnt& to, double r, bool beside) {
  const gp_Dir along(gp_Vec(from, to));
  const gp_Dir seam = beside ? along.Crossed(gp_Dir(0, 0, 1)) : gp_Dir(0, 0, 1);
  return BRepPrimAPI_MakeCylinder(gp_Ax2(from, along, seam), r, from.Distance(to)).Shape();
}

// The two cylinders fused, faces merged; null where the fuse fails.
TopoDS_Shape joined(double r1, double r2, bool beside) {
  BRepAlgoAPI_Fuse fuse(cylinder(kA, kB, r1, beside), cylinder(kC, kD, r2, beside));
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  return unify.Shape();
}

// The thick solid of `body`, its plane faces removed, `join`; null where
// it is not done.
TopoDS_Shape wall_of(const char* label, const TopoDS_Shape& body, GeomAbs_JoinType join) {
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
    maker.MakeThickSolidByJoin(body, open, -kWall, 1e-6, BRepOffset_Skin, false, false, join, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the thick solid raised '%s'\n", label, failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s: the thick solid not done: error %d\n", label,
                 static_cast<int>(maker.MakeOffset().Error()));
    return TopoDS_Shape();
  }
  return maker.Shape();
}

void check_rounded(const char* label, double r2, bool beside) {
  const TopoDS_Shape body = joined(kRadius, r2, beside);
  CHECK(port::valid(body));
  const TopoDS_Shape bore = joined(kRadius - kWall, r2 - kWall, beside);
  CHECK(port::valid(bore));
  if (body.IsNull() || bore.IsNull()) {
    return;
  }
  const TopoDS_Shape result = wall_of(label, body, GeomAbs_Arc);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // Less than the Sharp wall by the rounded inside corner along the crease
  // (its two halves about 49 mm each), at most 1 mm3 per mm of it.
  const double v = port::volume_of(result);
  const double sharp = port::volume_of(body) - port::volume_of(bore);
  std::printf("%s: %.4f mm3, the Sharp wall %.4f\n", label, v, sharp);
  CHECK(v < sharp - 1.0);
  CHECK(v > sharp - 100.0);
  // The inside of the wall (the faces off the body's surfaces) 2 mm from
  // the outside: the body's faces other than the end caps.
  BRep_Builder builder;
  TopoDS_Compound outside;
  builder.MakeCompound(outside);
  for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(faces.Current())).GetType() != GeomAbs_Plane) {
      builder.Add(outside, faces.Current());
    }
  }
  int inside = 0;
  for (TopExp_Explorer faces(result, TopAbs_FACE); faces.More(); faces.Next()) {
    BRepExtrema_DistShapeShape distance(faces.Current(), outside);
    CHECK(distance.IsDone());
    if (!distance.IsDone() || distance.Value() < 1e-6) {
      continue;
    }
    ++inside;
    if (std::abs(distance.Value() - kWall) > 1e-4) {
      std::fprintf(stderr, "%s: a face of the inside %.6f mm from the outside\n", label, distance.Value());
    }
    CHECK(std::abs(distance.Value() - kWall) <= 1e-4);
  }
  CHECK(inside >= 3);
  // Above and below the junction, where the cylinders touch: in the wall
  // 1 mm under the outside, in the bore 3 mm under it.
  for (const double sign : {1.0, -1.0}) {
    BRepClass3d_SolidClassifier in(result, gp_Pnt(kD.X(), kD.Y(), sign * (kRadius - 1.0)), 1e-7);
    CHECK(in.State() == TopAbs_IN);
    BRepClass3d_SolidClassifier out(result, gp_Pnt(kD.X(), kD.Y(), sign * (kRadius - 3.0)), 1e-7);
    CHECK(out.State() == TopAbs_OUT);
  }
}

void test_equal_cylinders_joined_rounded_inside() { check_rounded("equal radii", kRadius, true); }

void test_equal_cylinders_seams_through_touching_points_rounded_inside() {
  check_rounded("seams through the touching points", kRadius, false);
}

void test_smaller_branch_joined_rounded_inside() { check_rounded("smaller branch", 12.573, true); }

} // namespace

MITCAD_PORT_TEST("2850", test_equal_cylinders_joined_rounded_inside);
MITCAD_PORT_TEST("2850", test_equal_cylinders_seams_through_touching_points_rounded_inside);
MITCAD_PORT_TEST("2850", test_smaller_branch_joined_rounded_inside);
