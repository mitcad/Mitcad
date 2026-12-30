// SPDX-License-Identifier: MIT
// Port patch 7738 (mitcad#7738): the shell (the thick solid) of a body with a
// crease whose edges have a wide tolerance.
//
// The offset took two faces for smooth, and joined their offsets at their
// borders, within an angle of 4 asin (2 t / w), t the widest tolerance in the
// body and w the wall: 0.24 for 0.03 over 1. Faces meeting at a sine of 0.14
// had a wall that ended on the upper one's border, the cosine of the angle
// thick (0.9903), and at 0.37 with 0.06, 0.9285: valid solids both. Now faces
// are smooth where their offsets part by no more than their own edge's
// tolerance.
//
// The bodies: a block 60 x 24 x 15 with a ruled part 20 high on it whose front
// leans in, and a cylinder of 20 under a cone, half of them and the whole (the
// crease a ring without a corner). Shelled 1 inside, top and bottom open. Each
// is held against the same body with exact edges.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTop    = 20.0;
constexpr double kBottom = -15.0;
constexpr double kTurn   = 2.0 * 3.14159265358979323846;

TopoDS_Shape joined(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse fuse(a, b);
  if (!fuse.IsDone()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  return unify.Shape();
}

// The block, its upper front leaning in by `lean` over 20.
TopoDS_Shape block(double lean) {
  const auto outline = [](double front, double z) {
    BRepBuilderAPI_MakePolygon wire;
    wire.Add(gp_Pnt(0, front, z));
    wire.Add(gp_Pnt(60, front, z));
    wire.Add(gp_Pnt(60, 24, z));
    wire.Add(gp_Pnt(0, 24, z));
    wire.Close();
    return wire.Wire();
  };
  BRepOffsetAPI_ThruSections upper(true, true);
  upper.AddWire(outline(0.0, 0.0));
  upper.AddWire(outline(lean, kTop));
  upper.Build();
  return joined(upper.Shape(), BRepPrimAPI_MakeBox(gp_Pnt(0, 0, kBottom), gp_Pnt(60, 24, 0)).Shape());
}

// `angle` of a cylinder under a cone that leans in by `lean` over 20, the
// cone's seam along `seam` (the cylinder's along x).
TopoDS_Shape turned(double lean, double angle, const gp_Dir& seam = gp_Dir(1, 0, 0)) {
  return joined(BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), seam), 20.0, 20.0 - lean, kTop, angle).Shape(),
                BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, kBottom), gp_Dir(0, 0, 1)), 20.0, -kBottom, angle).Shape());
}

bool flat_at(const TopoDS_Shape& face, double z) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
  box.Get(x1, y1, z1, x2, y2, z2);
  return std::abs(z1 - z) < 1e-6 && std::abs(z2 - z) < 1e-6;
}

struct Wall {
  double volume = 0.0;
  double least  = 0.0; // the least distance of its inside edges from the kept faces
};

// The body, its edges and vertices known to `tolerance` (0: as they are),
// shelled 1 inside.
Wall shelled(const TopoDS_Shape& exact, double tolerance, GeomAbs_JoinType join) {
  Wall wall;
  CHECK(!exact.IsNull());
  if (exact.IsNull()) {
    return wall;
  }
  const TopoDS_Shape body = BRepBuilderAPI_Copy(exact).Shape();
  NCollection_List<TopoDS_Shape> open;
  TopoDS_Compound                kept;
  BRep_Builder                   builder;
  builder.MakeCompound(kept);
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    if (flat_at(it.Current(), kTop) || flat_at(it.Current(), kBottom)) {
      open.Append(it.Current());
    } else {
      builder.Add(kept, it.Current());
    }
  }
  CHECK(open.Extent() == 2);
  if (tolerance > 0.0) {
    ShapeFix_ShapeTolerance().SetTolerance(body, tolerance, TopAbs_EDGE);
    ShapeFix_ShapeTolerance().SetTolerance(body, tolerance, TopAbs_VERTEX);
  }
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, open, -1.0, 1e-6, BRepOffset_Skin, false, false, join, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the thick solid raised '%s'\n", failure.what());
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return wall;
  }
  const TopoDS_Shape result = maker.Shape();
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  wall.volume = port::volume_of(result);
  wall.least  = 1e9;
  for (const TopoDS_Edge& edge : port::edges_where(result, [](const gp_Pnt&) { return true; })) {
    const BRepAdaptor_Curve curve(edge);
    for (const double part : {0.05, 0.35, 0.5, 0.65, 0.95}) {
      const gp_Pnt p = curve.Value(curve.FirstParameter() + part * (curve.LastParameter() - curve.FirstParameter()));
      if (p.Z() > kTop - 0.01 || p.Z() < kBottom + 0.01) {
        continue;
      }
      const BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), kept);
      // (an edge of the outside lies on the kept faces)
      if (distance.IsDone() && distance.NbSolution() > 0 && distance.Value() > 0.5) {
        wall.least = std::min(wall.least, distance.Value());
      }
    }
  }
  return wall;
}

// The body with each of `tolerances` as with exact edges. The thickness within
// 0.0002 of the wall (it was 0.0097 short at the least), the volume within a
// millionth (it was 3.5 millionths over at the least).
void check_as_exact(const char* name, const TopoDS_Shape& body, std::initializer_list<double> tolerances,
                    GeomAbs_JoinType join) {
  const char* kind  = join == GeomAbs_Arc ? "Rounded" : "Sharp";
  const Wall  exact = shelled(body, 0.0, join);
  std::printf("%s, %s, exact: volume %.4f, least %.5f\n", name, kind, exact.volume, exact.least);
  CHECK(std::abs(exact.least - 1.0) <= 0.0002);
  for (const double tolerance : tolerances) {
    const Wall wide = shelled(body, tolerance, join);
    std::printf("%s, %s, %g wide: volume %.4f, least %.5f\n", name, kind, tolerance, wide.volume, wide.least);
    CHECK(std::abs(wide.least - 1.0) <= 0.0002);
    CHECK(std::abs(wide.volume - exact.volume) <= 1e-6 * exact.volume);
  }
}

void test_straight_crease_sharp() {
  check_as_exact("block 2.8", block(2.8), {0.025, 0.03}, GeomAbs_Intersection);
  check_as_exact("block 4", block(4.0), {0.045}, GeomAbs_Intersection);
  check_as_exact("block 8", block(8.0), {0.06}, GeomAbs_Intersection);
}

void test_half_round_crease_sharp() {
  check_as_exact("half 2.8", turned(2.8, 0.5 * kTurn), {0.03}, GeomAbs_Intersection);
  check_as_exact("half 8", turned(8.0, 0.5 * kTurn), {0.06}, GeomAbs_Intersection);
}

// With the seams of its two faces apart, the ring is two edges and its section
// comes in two pieces: with a wide tolerance the filler took both for borders,
// and patch 7704 took a section back in one piece only, and no closed one. (That
// is so at 0.075: the borders are 0.0697 from the section, and patch 7243 lets
// the filler reach twice the tolerance.)
void test_ring_without_a_corner() {
  for (const GeomAbs_JoinType join : {GeomAbs_Arc, GeomAbs_Intersection}) {
    check_as_exact("ring 2.8", turned(2.8, kTurn), {0.03, 0.075}, join);
    check_as_exact("ring 8", turned(8.0, kTurn), {0.06}, join);
    check_as_exact("ring 2.8, seams apart", turned(2.8, kTurn, gp_Dir(-1, std::sqrt(3.0), 0)), {0.075}, join);
  }
}

// The limit: the offsets part by the sine times the wall, 0.1386 for a lean of
// 2.8. Edges known to a little less have a crease; to a little more, the two
// offsets are one to the modeller and the wall ends on a border, 0.0097 short.
void test_edges_as_wide_as_the_offsets_part() {
  const TopoDS_Shape body = block(2.8);
  check_as_exact("block 2.8", body, {0.13}, GeomAbs_Intersection);
  const Wall smooth = shelled(body, 0.145, GeomAbs_Intersection);
  std::printf("block 2.8, Sharp, 0.145 wide: volume %.4f, least %.5f\n", smooth.volume, smooth.least);
  CHECK(std::abs(smooth.least - 0.9903) <= 0.0002);
}

} // namespace

MITCAD_PORT_TEST("7738", test_straight_crease_sharp);
MITCAD_PORT_TEST("7738", test_half_round_crease_sharp);
MITCAD_PORT_TEST("7738", test_ring_without_a_corner);
MITCAD_PORT_TEST("7738", test_edges_as_wide_as_the_offsets_part);
