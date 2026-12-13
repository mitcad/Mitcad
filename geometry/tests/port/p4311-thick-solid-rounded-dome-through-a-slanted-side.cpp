// SPDX-License-Identifier: MIT
// Port patch 4311 (mitcad#4311, MitCad Cloud report #1496): the rounded
// (arc join) thick solid of a body with a dome poking out through a slanted
// side, the dome standing on the removed bottom.
//
// The body, as the reported design builds it up to its dome: a profile in
// z = 0 (x 0..17.45, y 0 up to its top, an arc of 32 about the origin)
// turned a quarter turn about the x axis and on along an arc of 85.69 about
// a parallel axis, the two pieces fused; the part below z = 0 cut away; a
// wedge cut off past the plane through the side's bottom edge at x = 17.45
// turned 15 degrees in (x = 17.45 - z tan 15); a dome joined, a quarter
// disc of 30 in x = 0 revolved half a turn about -z through x > 0, poking
// out of the slanted side. Unified after each boolean. The bottom (z = 0)
// is removed, the offset 4 and 1 mm inside, the arc join (Rounded).
//
// The arc join extends the offsets of the faces along the bottom to it. The
// slanted side's offset face is bounded there by two edges, on either side
// of the dome's foot, and between them by the offset of the side's edge
// with the dome, a circle; extended, the circle crosses the line of the
// bottom's section at both its ends (y = +-24.58), and the first crossing
// found was kept for each end, so that the two ends swapped their vertices.
// The tube of the dome's edge, extended next, met a vertex at the far end
// of its section and raised "BRep_Tool:: no parameter on edge". The patch
// keeps the crossing nearest to the vertex it replaces.
//
// Expected: one valid solid, every vertex of it on the body's skin (the
// bottom left out) or the wall's thickness from it (the arc join's walls
// are the points within that distance of the skin), within 1e-4; its
// volume the kernel's in the OCCT lab (19 536.3 and 5600.12, DRAW printing
// six digits), within 1e-5. Without the patch: the raise.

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
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax1.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kSide = 17.449568045995118;  // the profile's width, the slanted side's foot
constexpr double kTop = 26.823731563826204;   // the profile's side's top, under its arc
constexpr double kArc = 32.0;                 // the profile's arc
constexpr double kAxis = -53.69267318488112;  // the sweep's second arc's axis, z
constexpr double kAlong = 85.69267318488112;  // that arc's radius
constexpr double kJoint = -49.373383634607485; // where the sweep's path ends, y

TopoDS_Shape unified(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return shape;
  }
  ShapeUpgrade_UnifySameDomain unify(shape);
  unify.Build();
  return unify.Shape();
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b, bool unify) {
  BRepAlgoAPI_Fuse fuse(a, b);
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return TopoDS_Shape();
  }
  return unify ? unified(fuse.Shape()) : fuse.Shape();
}

TopoDS_Shape cut(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Cut operation(a, b);
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  return unified(operation.Shape());
}

TopoDS_Shape turned(const TopoDS_Shape& shape, const gp_Ax1& axis, double degrees) {
  gp_Trsf turn;
  turn.SetRotation(axis, degrees * test::kPi / 180.0);
  return BRepBuilderAPI_Transform(shape, turn, true).Shape();
}

// The profile in z = 0: (0, 0), (17.45, 0), (17.45, 26.82), the arc of 32
// about the origin up to (0, 32), back to (0, 0).
TopoDS_Shape profile() {
  const gp_Pnt p0(0.0, 0.0, 0.0);
  const gp_Pnt p1(kSide, 0.0, 0.0);
  const gp_Pnt p2(kSide, kTop, 0.0);
  const gp_Pnt p3(0.0, kArc, 0.0);
  const double middle = 0.5 * (std::atan2(kTop, kSide) + 0.5 * test::kPi);
  const GC_MakeArcOfCircle arc(p2, gp_Pnt(kArc * std::cos(middle), kArc * std::sin(middle), 0.0), p3);
  if (!arc.IsDone()) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(p0, p1).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(p1, p2).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(arc.Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(p3, p0).Edge());
  if (!wire.IsDone()) {
    return TopoDS_Shape();
  }
  return BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
}

// The dome: the quarter disc of 30 in x = 0 (y >= 0, z >= 0) revolved half
// a turn about -z.
TopoDS_Shape dome() {
  const double r = 30.0;
  const gp_Pnt p0(0.0, 0.0, 0.0);
  const gp_Pnt p1(0.0, r, 0.0);
  const gp_Pnt pm(0.0, r * std::cos(0.25 * test::kPi), r * std::sin(0.25 * test::kPi));
  const gp_Pnt p2(0.0, 0.0, r);
  const GC_MakeArcOfCircle arc(p1, pm, p2);
  if (!arc.IsDone()) {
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
  return revol.Shape();
}

TopoDS_Shape body() {
  const TopoDS_Shape face = profile();
  if (face.IsNull()) {
    return face;
  }
  const gp_Ax1 x_axis(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0));
  BRepPrimAPI_MakeRevol first(face, x_axis, 0.5 * test::kPi);
  const TopoDS_Shape start = turned(face, x_axis, 90.0);
  const double along = std::asin(-kJoint / kAlong);
  BRepPrimAPI_MakeRevol second(start, gp_Ax1(gp_Pnt(0.0, 0.0, kAxis), gp_Dir(1.0, 0.0, 0.0)), along);
  if (!first.IsDone() || !second.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape swept = fused(first.Shape(), second.Shape(), false);
  if (swept.IsNull()) {
    return swept;
  }
  const TopoDS_Shape flat =
      cut(swept, BRepPrimAPI_MakeBox(gp_Pnt(-100.0, -100.0, -100.0), 200.0, 200.0, 100.0).Shape());
  const TopoDS_Shape past = turned(BRepPrimAPI_MakeBox(gp_Pnt(kSide, -200.0, -200.0), 200.0, 400.0, 400.0).Shape(),
                                   gp_Ax1(gp_Pnt(kSide, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0)), -15.0);
  if (flat.IsNull()) {
    return flat;
  }
  const TopoDS_Shape kept = cut(flat, past);
  const TopoDS_Shape cap = dome();
  if (kept.IsNull() || cap.IsNull()) {
    return TopoDS_Shape();
  }
  return fused(kept, cap, true);
}

bool at_bottom(const TopoDS_Shape& face) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  double x1 = 0.0, y1 = 0.0, z1 = 0.0, x2 = 0.0, y2 = 0.0, z2 = 0.0;
  box.Get(x1, y1, z1, x2, y2, z2);
  return std::abs(z1) < 1e-6 && std::abs(z2) < 1e-6;
}

void check_wall(double wall, double expected) {
  char what[64];
  std::snprintf(what, sizeof what, "rounded, inside %g", wall);
  const TopoDS_Shape shape = body();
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
    maker.MakeThickSolidByJoin(shape, removed, -wall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Arc);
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
  // Every vertex on the skin or the wall's thickness from it.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(result, TopAbs_VERTEX, vertices);
  double worst = 0.0;
  for (int i = 1; i <= vertices.Extent(); ++i) {
    BRepExtrema_DistShapeShape distance(vertices(i), skin);
    CHECK(distance.IsDone());
    if (distance.IsDone()) {
      const double d = distance.Value();
      worst = std::max(worst, std::min(std::abs(d), std::abs(d - wall)));
    }
  }
  const double v = std::abs(port::volume_of(result));
  std::printf("%s: %.6f mm3 (the lab's %.6f), %d vertices, the worst %.2e off the skin or the wall\n", what, v,
              expected, vertices.Extent(), worst);
  CHECK(worst <= 1e-4);
  CHECK(std::abs(v - expected) <= 1e-5 * expected);
}

void test_rounded_inside_4() { check_wall(4.0, 19536.3); }

void test_rounded_inside_1() { check_wall(1.0, 5600.12); }

} // namespace

MITCAD_PORT_TEST("4311", test_rounded_inside_4);
MITCAD_PORT_TEST("4311", test_rounded_inside_1);
