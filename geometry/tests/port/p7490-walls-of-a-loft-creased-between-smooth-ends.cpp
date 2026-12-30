// SPDX-License-Identifier: MIT
// Port patch 7490 (mitcad#7490): the wall of a ruled loft whose seams are smooth
// at both ends and creased between them.
//
// The loft of port patch 7330's test: eight faces, 18 high, from a rectangle with
// round corners (64 x 26, radius 4) up to a circle of radius 19.05. With true
// arcs at the foot's corners a corner runs at another speed than the rational
// arc above it, and the faces beside a seam, tangent at both its ends, meet at up
// to 1.65 degrees between them. The offsets of two such faces lie up to 0.029 mm
// apart along their seam for a wall of 1, and twice that for 2.
//
// The volumes expected are integrals over the levels of the offset rulings, made
// without OCCT.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_Mode.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Circle.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kX = 28.0; // the corners' centres
constexpr double kY = 9.0;
constexpr double kCorner = 4.0;
constexpr double kFoot = 2.0;
constexpr double kHeight = 18.0;

// A circle's arc as a rational quadratic.
TopoDS_Edge arc(double x, double y, double z, double radius, double from, double to) {
  const double half = 0.5 * (to - from);
  const double middle = 0.5 * (from + to);
  NCollection_Array1<gp_Pnt> poles(1, 3);
  poles(1) = gp_Pnt(x + radius * std::cos(from), y + radius * std::sin(from), z);
  poles(2) = gp_Pnt(x + radius * std::cos(middle) / std::cos(half), y + radius * std::sin(middle) / std::cos(half), z);
  poles(3) = gp_Pnt(x + radius * std::cos(to), y + radius * std::sin(to), z);
  NCollection_Array1<double> weights(1, 3);
  weights(1) = weights(3) = 1.0;
  weights(2) = std::cos(half);
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 1.0;
  NCollection_Array1<int> mults(1, 2);
  mults(1) = mults(2) = 3;
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, weights, knots, mults, 2);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

enum class Corners { TrueArcs, RationalArcs };

TopoDS_Edge corner(Corners kind, double x, double y, double z, double from) {
  if (kind == Corners::RationalArcs) {
    return arc(x, y, z, kCorner, from, from + kPi / 2.0);
  }
  const gp_Circ whole(gp_Ax2(gp_Pnt(x, y, z), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), kCorner);
  return BRepBuilderAPI_MakeEdge(whole, from, from + kPi / 2.0).Edge();
}

TopoDS_Wire outline(Corners kind, double z) {
  const double x = kX + kCorner;
  const double y = kY + kCorner;
  BRepBuilderAPI_MakeWire wire;
  wire.Add(corner(kind, kX, -kY, z, -kPi / 2.0));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(x, -kY, z), gp_Pnt(x, kY, z)).Edge());
  wire.Add(corner(kind, kX, kY, z, 0.0));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(kX, y, z), gp_Pnt(-kX, y, z)).Edge());
  wire.Add(corner(kind, -kX, kY, z, kPi / 2.0));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-x, kY, z), gp_Pnt(-x, -kY, z)).Edge());
  wire.Add(corner(kind, -kX, -kY, z, kPi));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-kX, -y, z), gp_Pnt(kX, -y, z)).Edge());
  return wire.Wire();
}

// The circle in eight pieces, each running at its ends at one proportion of the
// speed of the outline's piece below it (a rational quadratic arc's is twice
// its radius times the sine of half its angle).
TopoDS_Wire circle(double radius, double z) {
  const double long_side = 2.0 * kX;
  const double short_side = 2.0 * kY;
  const double corner = kCorner * std::sqrt(2.0);
  double low = 0.0;
  double high = 1.0 / long_side;
  for (int i = 0; i < 60; ++i) {
    const double c = 0.5 * (low + high);
    const double sum = std::asin(long_side * c) + std::asin(short_side * c) + 2.0 * std::asin(corner * c);
    (sum > kPi / 2.0 ? high : low) = c;
  }
  const double half_long = std::asin(long_side * low);
  const double half_short = std::asin(short_side * low);
  const double half_corner = std::asin(corner * low);
  BRepBuilderAPI_MakeWire wire;
  double at = -half_short - 2.0 * half_corner;
  for (const double half :
       {half_corner, half_short, half_corner, half_long, half_corner, half_short, half_corner, half_long}) {
    wire.Add(arc(0.0, 0.0, z, radius, at, at + 2.0 * half));
    at += 2.0 * half;
  }
  return wire.Wire();
}

double mesh_volume(const TopoDS_Shape& shape) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, true, false).Shape();
  const BRepMesh_IncrementalMesh mesh(copy, 0.005, false, 5.0 * kPi / 180.0);
  GProp_GProps props;
  BRepGProp::VolumeProperties(copy, props, false, false, true);
  return props.Mass();
}

TopoDS_Shape loft(Corners kind) {
  BRepOffsetAPI_ThruSections maker(true, true);
  maker.AddWire(outline(kind, kFoot));
  maker.AddWire(circle(19.05, kFoot + kHeight));
  maker.Build();
  return maker.IsDone() ? maker.Shape() : TopoDS_Shape();
}

struct Opening {
  const char* what;
  bool foot;
  bool top;
  double volume[2]; // of the walls 1 and 2 inside
};

// The wall `thick` inside, on a copy of the body, null where none is made.
TopoDS_Shape wall_of(const TopoDS_Shape& loft, const Opening& opening, double thick, GeomAbs_JoinType join) {
  const TopoDS_Shape body = BRepBuilderAPI_Copy(loft).Shape();
  NCollection_List<TopoDS_Shape> open;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box);
    const double z = box.CornerMin().Z();
    if (box.CornerMax().Z() - z < 0.1 && (z > kFoot + 0.5 * kHeight ? opening.top : opening.foot)) {
      open.Append(f.Current());
    }
  }
  CHECK(open.Extent() == (opening.foot ? 1 : 0) + (opening.top ? 1 : 0));
  try {
    OCC_CATCH_SIGNALS
    BRepOffsetAPI_MakeThickSolid maker;
    maker.MakeThickSolidByJoin(body, open, -thick, 1.0e-6, BRepOffset_Skin, false, false, join);
    if (maker.IsDone()) {
      return maker.Shape();
    }
  } catch (const Standard_Failure& failure) {
    std::printf("open %s, wall %g: %s\n", opening.what, thick, failure.what());
  }
  return TopoDS_Shape();
}

// The walls 1 and 2 inside: valid, no tolerance over `widest_allowed`, and the
// mesh's volume within `mesh_part` of the expected one.
void check_walls(Corners kind, const std::vector<Opening>& openings, const std::vector<GeomAbs_JoinType>& joins,
                 double widest_allowed, double mesh_part) {
  const TopoDS_Shape body = loft(kind);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 10);
  for (const Opening& opening : openings) {
    for (const GeomAbs_JoinType join : joins) {
      for (int thick = 1; thick <= 2; ++thick) {
        const TopoDS_Shape made = wall_of(body, opening, thick, join);
        CHECK(!made.IsNull());
        if (made.IsNull()) {
          std::printf("open %s, %s join, wall %d: none\n", opening.what, join == GeomAbs_Arc ? "arc" : "sharp", thick);
          continue;
        }
        const double expected = opening.volume[thick - 1];
        const double volume = mesh_volume(made);
        const double widest = port::max_tolerance(made);
        std::printf("open %s, %s join, wall %d: valid %d, faces %d, widest %.2g, volume %.2f of %.2f\n", opening.what,
                    join == GeomAbs_Arc ? "arc" : "sharp", thick, port::valid(made) ? 1 : 0,
                    port::count_of(made, TopAbs_FACE), widest, volume, expected);
        CHECK(port::valid(made));
        // The loft's eight faces, their offsets, the ends' rims and a kept end's two faces.
        CHECK(port::count_of(made, TopAbs_FACE) == (opening.foot && opening.top ? 18 : 19));
        CHECK(widest < widest_allowed);
        CHECK(std::abs(volume - expected) < mesh_part * expected);
      }
    }
  }
}

// The six walls of the report's table, each 1 and 2 inside. The seams' images
// are as wide as the offsets lie apart along them, 0.03 for a wall of 1 and 0.06
// for 2 (0.071 at a vertex). The mesh follows the image of a seam, which is on
// one of the two offsets, so its volume is up to 0.2 % off.
void test_walls_of_a_loft_creased_between_smooth_ends() {
  check_walls(Corners::TrueArcs,
              {{"at the foot", true, false, {3771.52, 7173.98}},
               {"at the top", false, true, {4199.89, 7881.07}},
               {"at both ends", true, true, {2746.92, 5343.93}}},
              {GeomAbs_Arc, GeomAbs_Intersection}, 0.1, 3.0e-3);
}

// The faces smooth in each other: every edge of the sharp wall lies on its faces.
void test_no_wide_edge_in_the_sharp_wall_of_a_smooth_loft() {
  check_walls(Corners::RationalArcs, {{"at the top", false, true, {4199.75, 7880.78}}}, {GeomAbs_Intersection}, 5.0e-3,
              1.0e-3);
}

// A block 60 x 24 x 15 under a ruled part 20 high, whose front leans back from the
// block's by `angle` at both ends of their edge and not at all at its middle.
TopoDS_Shape leaning_block(double angle) {
  const double back = 20.0 * std::tan(angle);
  NCollection_Array1<gp_Pnt> poles(1, 3);
  poles(1) = gp_Pnt(0.0, back, 20.0);
  poles(2) = gp_Pnt(30.0, -back, 20.0);
  poles(3) = gp_Pnt(60.0, back, 20.0);
  const auto ring = [](const TopoDS_Edge& front, double y, double z) {
    BRepBuilderAPI_MakeWire wire(front);
    wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(60.0, y, z), gp_Pnt(60.0, 24.0, z)).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(60.0, 24.0, z), gp_Pnt(0.0, 24.0, z)).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 24.0, z), gp_Pnt(0.0, y, z)).Edge());
    return wire.Wire();
  };
  const occ::handle<Geom_BezierCurve> front = new Geom_BezierCurve(poles);
  BRepOffsetAPI_ThruSections up(true, true);
  up.AddWire(ring(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(60.0, 0.0, 0.0)).Edge(), 0.0, 0.0));
  up.AddWire(ring(BRepBuilderAPI_MakeEdge(front).Edge(), back, 20.0));
  up.Build();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, -15.0), gp_Pnt(60.0, 24.0, 0.0)).Shape();
  ShapeUpgrade_UnifySameDomain one(BRepAlgoAPI_Fuse(up.Shape(), block).Shape());
  one.Build();
  return one.Shape();
}

// The wall 1 inside with arc joins, the block's top and bottom open.
TopoDS_Shape wall_of_leaning_block(double angle) {
  const TopoDS_Shape body = leaning_block(angle);
  CHECK(port::valid(body));
  NCollection_List<TopoDS_Shape> open;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box);
    if (box.CornerMax().Z() - box.CornerMin().Z() < 0.1) {
      open.Append(f.Current());
    }
  }
  CHECK(open.Extent() == 2);
  try {
    OCC_CATCH_SIGNALS
    BRepOffsetAPI_MakeThickSolid maker;
    maker.MakeThickSolidByJoin(body, open, -1.0, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Arc);
    if (maker.IsDone()) {
      return maker.Shape();
    }
  } catch (const Standard_Failure& failure) {
    std::printf("leaning by %g: %s\n", angle, failure.what());
  }
  return TopoDS_Shape();
}

// Two faces are smooth in each other up to a tenth of a radian: just inside that
// their offsets share the edge's image. Just outside, where the edge is smooth
// at its middle only, no tolerance stands for the gap between them: no wall is
// made rather than one with an edge that wide.
//
// The leaning is widest at the edge's ends, where the wall has a corner: one vertex
// for two sections' ends on the one offset and one on the other, each as wide as the
// edge. The kernel puts it at the mean of the three (BRepLib::BoundingVertex), so it
// reaches two thirds of the gap further than the edge's tolerance.
void test_faces_leaning_apart_just_under_and_over_the_limit() {
  const TopoDS_Shape under = wall_of_leaning_block(std::atan(0.095));
  CHECK(!under.IsNull());
  if (!under.IsNull()) {
    constexpr double kWidestGap = 0.1; // of offsets 1 away, a tenth of a radian apart
    const double volume = mesh_volume(under);
    double widest_edge = 0.0;
    for (TopExp_Explorer e(under, TopAbs_EDGE); e.More(); e.Next()) {
      widest_edge = std::max(widest_edge, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
    }
    const double widest = port::max_tolerance(under);
    std::printf("leaning by 0.095: valid %d, widest edge %.4f, widest of all %.4f, volume %.2f\n",
                port::valid(under) ? 1 : 0, widest_edge, widest, volume);
    CHECK(port::valid(under));
    CHECK(widest_edge < kWidestGap);
    CHECK(widest < kWidestGap + 2.0 / 3.0 * kWidestGap);
    CHECK(std::abs(volume - 5705.14) < 3.0e-3 * 5705.14);
  }
  const TopoDS_Shape over = wall_of_leaning_block(std::atan(0.105));
  CHECK(over.IsNull() || port::max_tolerance(over) < 0.01);
}

} // namespace

MITCAD_PORT_TEST("7490", test_walls_of_a_loft_creased_between_smooth_ends);
MITCAD_PORT_TEST("7490", test_no_wide_edge_in_the_sharp_wall_of_a_smooth_loft);
MITCAD_PORT_TEST("7490", test_faces_leaning_apart_just_under_and_over_the_limit);
