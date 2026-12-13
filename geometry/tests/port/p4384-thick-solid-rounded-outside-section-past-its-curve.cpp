// SPDX-License-Identifier: MIT
// Port patch 4384 (mitcad#4384, follow-up of mitcad#4316, MitCad Cloud
// report #1496): the rounded (arc join) thick solid outside the whole
// mirrored design, the bottom removed.
//
// The body is built as the OCCT lab's case 4316-shell-rounded-outside-
// whole-mirrored-body builds it: a profile in z = 0 (x -17.45..17.45 from
// y = 0 up to y = 26.82, its top an arc of 32 about the origin) turned a
// quarter turn about the x axis, on along an arc of 85.69 about a parallel
// axis, and a third piece (the profile from y = 12) turned about a tighter
// axis (the sweep's tight end). The part below z = 0 is cut away, both
// sides are cut 15 degrees in about their feet at x = +-17.45, and a dome of
// 30 about the origin (a quarter disc revolved a full turn) is joined.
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
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTop = 32.0;                      // the profile's top arc
constexpr double kSide = 17.449568045995118;       // the sides' feet, +-x
constexpr double kHeight = 26.823731563826204;     // the profile's corners, y
constexpr double kArcCentre = -53.69267318488112;  // the sweep's arc, z of its axis
constexpr double kArcRadius = 85.69267318488112;   // the sweep's arc
constexpr double kTightCentre = -37.850021881593904; // the tight end's axis, y
constexpr double kJoinY = -49.373383634607485;     // where the pieces meet
constexpr double kJoinZ = 16.34662454175742;
constexpr double kWall = 4.0;

double radians(double degrees) {
  return degrees * test::kPi / 180.0;
}

TopoDS_Shape unified(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return shape;
  }
  ShapeUpgrade_UnifySameDomain unify(shape);
  unify.Build();
  return unify.Shape();
}

TopoDS_Shape cut(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  if (a.IsNull() || b.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut operation(a, b);
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  return operation.Shape();
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  if (a.IsNull() || b.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Fuse operation(a, b);
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  return operation.Shape();
}

TopoDS_Shape turned(const TopoDS_Shape& shape, const gp_Pnt& at, const gp_Dir& axis, double degrees) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(at, axis), radians(degrees));
  return BRepBuilderAPI_Transform(shape, turn, true).Shape();
}

TopoDS_Shape revolved(const TopoDS_Shape& shape, const gp_Pnt& at, const gp_Dir& axis, double degrees) {
  if (shape.IsNull()) {
    return TopoDS_Shape();
  }
  BRepPrimAPI_MakeRevol revol(shape, gp_Ax1(at, axis), radians(degrees));
  return revol.IsDone() ? revol.Shape() : TopoDS_Shape();
}

// The profile in z = 0: x -17.45..17.45 from y = low up to the corners at
// y = 26.82, its top the arc of 32 about the origin through (0, 32).
TopoDS_Shape profile(double low) {
  const gp_Pnt v0(-kSide, low, 0.0);
  const gp_Pnt v1(kSide, low, 0.0);
  const gp_Pnt v2(kSide, kHeight, 0.0);
  const gp_Pnt v3(-kSide, kHeight, 0.0);
  const double from = std::atan2(kHeight, kSide);
  const gp_Circ top(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), kTop);
  const GC_MakeArcOfCircle arc(top, from, test::kPi - from, true);
  if (!arc.IsDone()) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(v0, v1).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(v1, v2).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(arc.Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(v3, v0).Edge());
  if (!wire.IsDone()) {
    return TopoDS_Shape();
  }
  return BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
}

// The whole mirrored body (see the header).
TopoDS_Shape whole() {
  const gp_Dir x(1.0, 0.0, 0.0);
  const double along = std::asin(-kJoinY / kArcRadius) * 180.0 / test::kPi;
  const double tight = 180.0 - std::atan2(kJoinZ, kJoinY - kTightCentre) * 180.0 / test::kPi;
  const TopoDS_Shape start = profile(0.0);
  if (start.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape first = revolved(start, gp_Pnt(0.0, 0.0, 0.0), x, 90.0);
  const TopoDS_Shape upright = turned(start, gp_Pnt(0.0, 0.0, 0.0), x, 90.0);
  const TopoDS_Shape second = revolved(upright, gp_Pnt(0.0, 0.0, kArcCentre), x, along);
  const TopoDS_Shape narrow = profile(12.0);
  if (narrow.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape moved = turned(turned(narrow, gp_Pnt(0.0, 0.0, 0.0), x, 90.0), gp_Pnt(0.0, 0.0, kArcCentre), x,
                                    along);
  const TopoDS_Shape third = revolved(moved, gp_Pnt(0.0, kTightCentre, 0.0), x, tight);
  const TopoDS_Shape swept = fused(fused(first, second), third);
  const TopoDS_Shape below = BRepPrimAPI_MakeBox(gp_Pnt(-100.0, -100.0, -100.0), 200.0, 200.0, 100.0).Shape();
  const TopoDS_Shape flat = unified(cut(swept, below));
  const TopoDS_Shape past_plus =
      turned(BRepPrimAPI_MakeBox(gp_Pnt(kSide, -200.0, -200.0), 200.0, 400.0, 400.0).Shape(), gp_Pnt(kSide, 0.0, 0.0),
             gp_Dir(0.0, 1.0, 0.0), -15.0);
  const TopoDS_Shape past_minus =
      turned(BRepPrimAPI_MakeBox(gp_Pnt(-kSide - 200.0, -200.0, -200.0), 200.0, 400.0, 400.0).Shape(),
             gp_Pnt(-kSide, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0), 15.0);
  const TopoDS_Shape kept = unified(cut(unified(cut(flat, past_plus)), past_minus));
  const gp_Pnt p0(0.0, 0.0, 0.0);
  const gp_Pnt p1(0.0, 30.0, 0.0);
  const gp_Pnt p2(0.0, 0.0, 30.0);
  const gp_Circ dome(gp_Ax2(p0, x, gp_Dir(0.0, 1.0, 0.0)), 30.0);
  const GC_MakeArcOfCircle arc(dome, 0.0, 0.5 * test::kPi, true);
  if (kept.IsNull() || !arc.IsDone()) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakeWire wire(BRepBuilderAPI_MakeEdge(p0, p1).Edge(), BRepBuilderAPI_MakeEdge(arc.Value()).Edge(),
                               BRepBuilderAPI_MakeEdge(p2, p0).Edge());
  if (!wire.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Face disc = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return unified(fused(kept, revolved(disc, p0, gp_Dir(0.0, 0.0, -1.0), 360.0)));
}

bool at_bottom(const TopoDS_Shape& face) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  double x1 = 0.0, y1 = 0.0, z1 = 0.0, x2 = 0.0, y2 = 0.0, z2 = 0.0;
  box.Get(x1, y1, z1, x2, y2, z2);
  return std::abs(z1) < 1e-3 && std::abs(z2) < 1e-3;
}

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
