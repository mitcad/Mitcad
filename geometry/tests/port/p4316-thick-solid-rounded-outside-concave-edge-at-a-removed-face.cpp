// SPDX-License-Identifier: MIT
// Port patch 4316 (mitcad#4316, MitCad Cloud report #1496): the rounded
// (arc join) thick solid outside a body with a concave edge that reaches the
// removed face.
//
// Outside, the offsets of two faces meeting along a concave edge cross each
// other, and their section ends on the removed face (the cap) between the
// cap's sections with the two offsets. Those sections are extended past
// that point: the cap's section with each offset is the offset of its
// original edge, extended to the vertex the face's moved edge gives. So
// the point where they cross lies inside the sections, and the 2D
// intersections cut them there twice: on the cap and on each face. The two
// cuts keep opposite sides of the point. BRepAlgo_Loop::CutEdge sorted
// both cuts to one parameter, and where the start of a piece came before
// the end of one, it made a piece of no length out of them. That lost the
// whole edge, the offset faces got no loop, and the thick solid was not
// done. The patch puts the end first. The pieces on both sides are made,
// and the loops drop the one that hangs past the corner.
//
// 1. An L block (40 x 40 less a 20 x 20 corner, 20 high), the bottom
//    removed, Rounded 4 outside. The grown body is the block's Minkowski
//    sum with a ball of 4, cut at z = 0. Its section at height z is the L
//    grown by 4 (up to z = 20) or by sqrt(16 - (z - 20)^2) above. The L
//    grown by r has the area 1200 + 160 r + (5 pi / 4 - 1) r^2: five convex
//    corners add quarter discs, and the concave one counts the r by r
//    square where the two strips overlap twice. So the wall's volume is
//    20 (A(4) - 1200) + 4800 + 160 * 4 pi + (5 pi / 4 - 1) * 128 / 3.
// 2. The lens of geometry.port.4307: a block x -40..17.45, y -40..40,
//    z 0..40, its side at x = 17.45 turned 15 degrees in about its bottom
//    edge, and a dome of 30 about the origin standing on the bottom and
//    poking out through that side. The bottom is removed, Rounded 4
//    outside. The dome's edge with the side is concave. The section of
//    their offsets meets the bottom at y = +-26.27. The bottom's sections
//    ran to y = +-24.18 on the side (the side's moved edge) and to the
//    dome's moved foot (x = 19.78).
// 3. The cap of geometry.port.4307: the same block with a dome of 20 about
//    (0, 0, 8) standing on its own flat foot at z = 8, poking out through
//    the side above the bottom. Its edge with the side stays above the
//    bottom, so it built before the patch too: a guard that the patch
//    leaves such a wall as it was.
//
// Expected: one valid solid, every vertex of it on the body's skin (the
// bottom left out) or 4 from it within 1e-4. On the bottom's plane the
// slanted side's offset, extended down to the bottom, is 4 / cos 15 from the
// side's foot, which counts there too. The L block's volume is the
// formula's within 1e-6. The lens's and the cap's volumes are the kernel's
// in the OCCT lab (case 4316-shell-rounded-outside-concave-edge-at-the-
// removed-face) within 1e-5 (DRAW prints six digits). Without the patch
// the L block and the lens are not done.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax1.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kSide = 17.449568045995118; // the slanted side's foot, x
constexpr double kWall = 4.0;

TopoDS_Shape unified(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return shape;
  }
  ShapeUpgrade_UnifySameDomain unify(shape);
  unify.Build();
  return unify.Shape();
}

TopoDS_Shape cut(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Cut operation(a, b);
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  return unified(operation.Shape());
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse operation(a, b);
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  return unified(operation.Shape());
}

// The L block: 40 x 40 x 20 less the corner x 20..40, y 20..40.
TopoDS_Shape ell() {
  return cut(BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 40.0, 40.0, 20.0).Shape(),
             BRepPrimAPI_MakeBox(gp_Pnt(20.0, 20.0, -10.0), 40.0, 40.0, 40.0).Shape());
}

// The block of geometry.port.4307 with its side at x = 17.45 turned 15
// degrees in about its bottom edge, and a dome joined: the region of x = 0
// with y >= 0 and z >= centre within r of (0, 0, centre), revolved half a
// turn about -z through x > 0.
TopoDS_Shape domed(double r, double centre) {
  const TopoDS_Shape block =
      BRepPrimAPI_MakeBox(gp_Pnt(-40.0, -40.0, 0.0), kSide + 100.0, 80.0, 40.0).Shape();
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(kSide, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0)), -15.0 * test::kPi / 180.0);
  const TopoDS_Shape past =
      BRepBuilderAPI_Transform(BRepPrimAPI_MakeBox(gp_Pnt(kSide, -200.0, -200.0), 200.0, 400.0, 400.0).Shape(),
                               turn, true)
          .Shape();
  const TopoDS_Shape kept = cut(block, past);
  const gp_Pnt p0(0.0, 0.0, centre);
  const gp_Pnt p1(0.0, r, centre);
  const gp_Pnt pm(0.0, r * std::cos(0.25 * test::kPi), centre + r * std::sin(0.25 * test::kPi));
  const gp_Pnt p2(0.0, 0.0, centre + r);
  const GC_MakeArcOfCircle arc(p1, pm, p2);
  if (kept.IsNull() || !arc.IsDone()) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakeWire wire(BRepBuilderAPI_MakeEdge(p0, p1).Edge(), BRepBuilderAPI_MakeEdge(arc.Value()).Edge(),
                               BRepBuilderAPI_MakeEdge(p2, p0).Edge());
  if (!wire.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Face disc = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  BRepPrimAPI_MakeRevol revol(disc, gp_Ax1(p0, gp_Dir(0.0, 0.0, -1.0)), test::kPi);
  if (!revol.IsDone()) {
    return TopoDS_Shape();
  }
  return fused(kept, revol.Shape());
}

bool at_bottom(const TopoDS_Shape& face) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  double x1 = 0.0, y1 = 0.0, z1 = 0.0, x2 = 0.0, y2 = 0.0, z2 = 0.0;
  box.Get(x1, y1, z1, x2, y2, z2);
  return std::abs(z1) < 1e-6 && std::abs(z2) < 1e-6;
}

void check_wall(const char* what, const TopoDS_Shape& shape, double expected, double tolerance) {
  CHECK(port::valid(shape));
  if (!port::valid(shape)) {
    return;
  }
  NCollection_List<TopoDS_Shape> removed;
  TopoDS_Compound skin;
  BRep_Builder builder;
  builder.MakeCompound(skin);
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    if (at_bottom(it.Current())) {
      removed.Append(it.Current());
    } else {
      builder.Add(skin, it.Current());
    }
  }
  CHECK(removed.Extent() == 1);
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(shape, removed, kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Arc);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the thick solid raised '%s'\n", what, failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::printf("%s: not done\n", what);
    return;
  }
  const TopoDS_Shape result = maker.Shape();
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // Every vertex on the skin or the wall's thickness from it. On the
  // bottom's plane, the slanted side's offset is extended down to the
  // removed bottom (x = 17.45 + 4 / cos 15 there). Its nearest point of the
  // skin is the side's foot, 4 / cos 15 away, not 4: that distance counts
  // there too (the lens and the cap; the L block has no slanted side).
  const double extended = kWall / std::cos(15.0 * test::kPi / 180.0);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(result, TopAbs_VERTEX, vertices);
  double worst = 0.0;
  for (int i = 1; i <= vertices.Extent(); ++i) {
    BRepExtrema_DistShapeShape distance(vertices(i), skin);
    CHECK(distance.IsDone());
    if (distance.IsDone()) {
      const double d = distance.Value();
      double off = std::min(std::abs(d), std::abs(d - kWall));
      if (std::abs(BRep_Tool::Pnt(TopoDS::Vertex(vertices(i))).Z()) < 1e-6) {
        off = std::min(off, std::abs(d - extended));
      }
      worst = std::max(worst, off);
    }
  }
  const double v = std::abs(port::volume_of(result));
  std::printf("%s: %.6f mm3 (expected %.6f), %d vertices, the worst %.2e off the skin or the wall\n", what, v,
              expected, vertices.Extent(), worst);
  CHECK(worst <= 1e-4);
  CHECK(std::abs(v - expected) <= tolerance * expected);
}

void test_ell_rounded_outside() {
  const double r = kWall;
  const double corners = 1.25 * test::kPi - 1.0; // the area's factor of r^2
  const double grown = 1200.0 + 160.0 * r + corners * r * r;
  const double expected =
      20.0 * (grown - 1200.0) + 1200.0 * r + 160.0 * 0.25 * test::kPi * r * r + corners * (2.0 / 3.0) * r * r * r;
  check_wall("an L block, rounded, outside 4", ell(), expected, 1e-6);
}

void test_lens_rounded_outside() {
  check_wall("the lens (a dome of 30 on the bottom), rounded, outside 4", domed(30.0, 0.0), 64813.2, 1e-5);
}

void test_cap_rounded_outside() {
  check_wall("the cap (a dome of 20 on its own foot), rounded, outside 4", domed(20.0, 8.0), 63568.5, 1e-5);
}

} // namespace

MITCAD_PORT_TEST("4316", test_ell_rounded_outside);
MITCAD_PORT_TEST("4316", test_lens_rounded_outside);
MITCAD_PORT_TEST("4316", test_cap_rounded_outside);
