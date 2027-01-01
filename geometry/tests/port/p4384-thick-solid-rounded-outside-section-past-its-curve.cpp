// SPDX-License-Identifier: MIT
// Port patch 4384 (mitcad#4384, follow-up of mitcad#4316, MitCad Cloud
// report #1496): the rounded (arc join) thick solid outside the whole
// mirrored design, the bottom removed.
//
// The body, the whole mirrored design with the sweep's tight end, is in
// domed_sweep.hpp.
//
// Outside, the offset of each slanted side meets the offset of the sweep's
// tight end. Their section is an edge of both offsets, and it ends where
// the side's offset ends, 4 sin 15 = 1.035 above the bottom. Extending the
// offsets down to the bottom (BRepOffset_Tool::ExtentFace) gives that edge a
// vertex on the bottom. On the +x side the side's offset is extended first:
// the edge's pcurve on its plane is extended to the plane's bounds, and the
// edge is that pcurve alone. On the -x side the tight end's offset is
// extended first. There the edge's pcurve is a whole line (an iso of the
// offset's B-spline surface), which ExtentEdge leaves as it is, and the edge
// kept its 3D curve, which ends 1.035 above the bottom. The vertex on the
// bottom lies on the line at -0.063, past that curve's start at 0, and the
// edge got the range from -0.063: BRepCheck_InvalidRange. The patch gives
// such an edge, where its vertices lie past its 3D curve, the line alone
// on the enlarged face over the new range; the 3D curve is then made from
// it, the iso of the enlarged surface.
//
// Expected: one valid solid, every vertex of it on the body's skin (the
// bottom left out) or 4 from it within 1e-4; on the bottom's plane the
// slanted sides' offsets, extended down to the bottom, are 4 / cos 15 from
// the sides' feet, which counts there too. The volume is the OCCT lab's
// (35 176.2) within 1e-5. Without the patch the wall is invalid.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRep_Builder.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Compound.hxx>

#include "domed_sweep.hpp"
#include "port_test.hpp"

namespace {

using port::domed_sweep::at_bottom;
using port::domed_sweep::radians;
using port::domed_sweep::whole;

constexpr double kWall = 4.0;

void test_whole_mirrored_rounded_outside() {
  const TopoDS_Shape shape = whole();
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
    std::fprintf(stderr, "the thick solid raised '%s'\n", failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::printf("the whole mirrored body, rounded, outside 4: not done\n");
    return;
  }
  const TopoDS_Shape result = maker.Shape();
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  const double extended = kWall / std::cos(radians(15.0));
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
  const double expected = 35176.2;
  const double v = std::abs(port::volume_of(result));
  std::printf("the whole mirrored body, rounded, outside 4: %.6f mm3 (expected %.1f), %d vertices, the worst %.2e "
              "off the skin or the wall\n",
              v, expected, vertices.Extent(), worst);
  CHECK(worst <= 1e-4);
  CHECK(std::abs(v - expected) <= 1e-5 * expected);
}

} // namespace

MITCAD_PORT_TEST("4384", test_whole_mirrored_rounded_outside);
