// SPDX-License-Identifier: MIT

// Port patch 8392 (W-392): the common part of two blocks whose roundings run out on the
// same slightly curved end face was valid and empty, and their union one of them alone.
//
// To split a solid, the boolean asks which face comes next round an edge. It takes a
// point on each face a small step from the edge, and wanted it on the surface to 1e-12
// mm. On a surface of radius 4000 the digits do not go that far. It then took the
// direction from the edge's curve, which is beside the surface by up to its tolerance
// (5e-5 mm where a rounding touches the end face), and over a step of 5e-4 mm that is
// more than the rounding turns away from the end face it touches.
//
// Every pair is asked for in both orders. The volumes are checked against the same two
// blocks without the rounding, whose boolean was right.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <string>
#include <utility>
#include <vector>

#include <BOPAlgo_Splitter.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepTools.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomConvert.hxx>
#include <GeomLProp_SLProps.hxx>
#include <GeomLib.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BoundedSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

using Surface = occ::handle<Geom_Surface>;

constexpr double kRadius = 0.95;

// A block cut by a wall and by the end face, and the same with the edge between the
// two rounded.
struct Block {
  TopoDS_Shape sharp;
  TopoDS_Shape rounded;
};

Surface surface_of(const TopoDS_Shape& face) {
  TopLoc_Location location;
  return BRep_Tool::Surface(TopoDS::Face(face), location);
}

// The surface between the parameters, run on tangentially by 25 on every side.
Surface run_on(const Surface& surface, double u0, double u1, double v0, double v1) {
  occ::handle<Geom_BoundedSurface> longer =
      GeomConvert::SurfaceToBSplineSurface(new Geom_RectangularTrimmedSurface(surface, u0, u1, v0, v1));
  for (const bool in_u : {true, false}) {
    for (const bool after : {true, false}) {
      GeomLib::ExtendSurfByLength(longer, 25.0, 1, in_u, after);
    }
  }
  return longer;
}

TopoDS_Shape behind(const TopoDS_Shape& solid, const Surface& surface, const gp_Pnt& inside) {
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(surface, 1.0e-7).Face();
  return BRepAlgoAPI_Common(solid, BRepPrimAPI_MakeHalfSpace(face, inside).Solid()).Shape();
}

Block block_of(const TopoDS_Shape& box, const Surface& wall, const Surface& end, const gp_Pnt& inside) {
  Block block;
  block.sharp = behind(behind(box, wall, inside), end, inside);
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapesAndAncestors(block.sharp, TopAbs_EDGE, TopAbs_FACE, faces);
  std::vector<TopoDS_Edge> between;
  for (int e = 1; e <= faces.Extent(); ++e) {
    bool of_wall = false;
    bool of_end = false;
    for (const TopoDS_Shape& face : faces(e)) {
      of_wall = of_wall || surface_of(face) == wall;
      of_end = of_end || surface_of(face) == end;
    }
    if (of_wall && of_end) {
      between.push_back(TopoDS::Edge(faces.FindKey(e)));
    }
  }
  CHECK(!between.empty());
  block.rounded = port::rounded(block.sharp, between, kRadius);
  CHECK(port::valid(block.rounded) && port::count_of(block.rounded, TopAbs_SOLID) == 1);
  return block;
}

// The volume of a block, measured in two halves. The integral over the uncut second
// block of the reported pair is 0.0036 too large, whatever accuracy is asked for; cut by
// planes into 2 to 34 equal slices it is the same to 3e-6. (A cut at x = 3 or 12 does not help.)
double volume_in_halves(const TopoDS_Shape& block) {
  const TopoDS_Shape half = BRepPrimAPI_MakeBox(gp_Pnt(-50.0, -50.0, -50.0), gp_Pnt(15.0, 50.0, 50.0)).Shape();
  return port::volume_of(BRepAlgoAPI_Common(block, half).Shape())
         + port::volume_of(BRepAlgoAPI_Cut(block, half).Shape());
}

// The common part, the union and the difference of two blocks, in both orders. The
// roundings take off `least` to `most` of the common part of the sharp ones.
void check_pair(const std::string& what, const Block& a, const Block& b, double least, double most) {
  const double sharp = port::volume_of(BRepAlgoAPI_Common(a.sharp, b.sharp).Shape());
  const double first = volume_in_halves(a.rounded);
  const double second = volume_in_halves(b.rounded);
  for (const bool turned : {false, true}) {
    const TopoDS_Shape& p = turned ? b.rounded : a.rounded;
    const TopoDS_Shape& q = turned ? a.rounded : b.rounded;
    const TopoDS_Shape common = BRepAlgoAPI_Common(p, q).Shape();
    const TopoDS_Shape fused = BRepAlgoAPI_Fuse(p, q).Shape();
    const TopoDS_Shape cut = BRepAlgoAPI_Cut(p, q).Shape();
    const double both = port::volume_of(common);
    const double all = port::volume_of(fused);
    const double left = port::volume_of(cut);
    std::printf("%s%s: %.4f and %.4f, common %.4f (sharp %.4f), union %.4f, difference %.4f\n", what.c_str(),
                turned ? ", turned" : "", first, second, both, sharp, all, left);
    CHECK(port::valid(common) && port::valid(fused) && port::valid(cut));
    CHECK(port::count_of(common, TopAbs_SOLID) == 1);
    CHECK(port::count_of(fused, TopAbs_SOLID) == 1);
    CHECK(sharp - both > least && sharp - both < most);
    CHECK(std::abs(both + all - first - second) < 1.0e-3);
    CHECK(std::abs(left + both - (turned ? second : first)) < 1.0e-3);
  }
}

// One long side of the reported wedge, 31 long, from 1.1 beside its middle to a bend of
// 0.025.
occ::handle<Geom_BSplineCurve> side_of_wedge(double sign) {
  constexpr double kLong = 31.0, kFront = 1.1, kNose = 0.025, kEnd = kLong - kNose;
  std::vector<gp_Pnt> points;
  for (int i = 0; i <= 12; ++i) {
    const double q = i / 12.0;
    points.emplace_back(kEnd * i / 12.0, sign * (kNose + (kFront - kNose) * (1.0 - q) * (1.0 + 0.45 * q)), 0.0);
  }
  for (int i = 1; i < 6; ++i) {
    const double angle = test::kPi / 2.0 * i / 6.0;
    points.emplace_back(kEnd + kNose * std::sin(angle), sign * kNose * std::cos(angle), 0.0);
  }
  points.emplace_back(kLong, 0.0, 0.0);
  const occ::handle<NCollection_HArray1<gp_Pnt>> all =
      new NCollection_HArray1<gp_Pnt>(1, static_cast<int>(points.size()));
  for (std::size_t i = 0; i < points.size(); ++i) {
    all->SetValue(static_cast<int>(i) + 1, points[i]);
  }
  GeomAPI_Interpolate curve(all, false, 1.0e-9);
  curve.Load(gp_Vec(1.0, -sign * 0.0196, 0.0), gp_Vec(0.0, -sign, 0.0), true);
  curve.Perform();
  return curve.Curve();
}

// The reported blocks: those of the wedge's four walls, a loft through three sections
// whose size grows by `lean` over 40. The end face has a radius of 4000.
std::vector<Block> blocks_of_wedge(double lean) {
  constexpr double kDeep = 40.0;
  const occ::handle<Geom_BSplineCurve> up = side_of_wedge(1.0);
  const occ::handle<Geom_BSplineCurve> low = side_of_wedge(-1.0);
  const gp_Pnt tip(-0.3, 0.0, 0.0);
  const auto section = [&](double z, double size) {
    gp_Trsf scale;
    scale.SetScale(gp_Pnt(12.0, 0.0, 0.0), size);
    gp_Trsf move;
    move.SetTranslation(gp_Vec(0.02 * z, 0.05 * z, z));
    BRepBuilderAPI_MakeWire wire;
    wire.Add(BRepBuilderAPI_MakeEdge(tip, up->StartPoint()).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(up).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(low).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(low->StartPoint(), tip).Edge());
    return TopoDS::Wire(BRepBuilderAPI_Transform(wire.Wire(), move * scale, true).Shape());
  };
  BRepOffsetAPI_ThruSections loft(true, false, 1.0e-7);
  loft.AddWire(section(5.0, 1.0 - lean / 8.0));
  loft.AddWire(section(-kDeep / 2.0, 1.0 + lean / 2.0));
  loft.AddWire(section(-kDeep, 1.0 + lean));
  loft.CheckCompatibility(false);
  loft.Build();

  constexpr double kEndRadius = 4000.0;
  const occ::handle<Geom_Circle> circle =
      new Geom_Circle(gp_Ax2(gp_Pnt(12.0, 0.0, -kEndRadius), gp_Dir(0, -1, 0), gp_Dir(0, 0, 1)), kEndRadius);
  const Surface end = new Geom_RectangularTrimmedSurface(
      new Geom_SurfaceOfLinearExtrusion(new Geom_TrimmedCurve(circle, -60.0 / kEndRadius, 60.0 / kEndRadius),
                                        gp_Dir(0, 1, 0)),
      -60.0, 60.0, false);
  const TopoDS_Shape wedge = behind(loft.Shape(), end, gp_Pnt(12.0, 0.0, -20.0));
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-6.0, -7.0, -20.0), gp_Pnt(36.0, 7.0, 6.0)).Shape();

  std::vector<Block> blocks;
  for (TopExp_Explorer x(wedge, TopAbs_FACE); x.More(); x.Next()) {
    const TopoDS_Face face = TopoDS::Face(x.Current());
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    const double middle = props.CentreOfMass().Z();
    if (middle > -5.0 || middle < -kDeep + 5.0) {
      continue; // an end of the wedge, not a wall
    }
    // The wall without its bend, where it is tighter than twice the ball.
    const Surface wall = BRep_Tool::Surface(face);
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    constexpr int kSteps = 20000;
    const auto tight = [&](int i) {
      GeomLProp_SLProps at(wall, u0 + (u1 - u0) * i / kSteps, 0.5 * (v0 + v1), 2, 1.0e-12);
      return at.IsCurvatureDefined()
             && std::max(std::abs(at.MaxCurvature()), std::abs(at.MinCurvature())) * kRadius > 0.5;
    };
    int from = 0;
    while (from < kSteps && tight(from)) {
      ++from;
    }
    int to = from;
    while (to < kSteps && !tight(to + 1)) {
      ++to;
    }
    blocks.push_back(block_of(box, run_on(wall, u0 + (u1 - u0) * from / kSteps, u0 + (u1 - u0) * to / kSteps, v0, v1),
                              end, gp_Pnt(12.0, -0.5, -10.0)));
  }
  CHECK(blocks.size() == 4);
  return blocks;
}

// The reported pair, a flat wall at the wedge's front and a free-form one along it.
void test_reported_blocks() {
  const std::vector<Block> blocks = blocks_of_wedge(0.0);
  if (blocks.size() != 4) {
    return;
  }
  CHECK_NEAR_TOL(port::volume_of(blocks[1].rounded), 10246.418, 1.0e-6);
  CHECK_NEAR_TOL(port::volume_of(blocks[2].rounded), 5959.588, 1.0e-6);
  check_pair("reported", blocks[1], blocks[2], 5.0, 13.0);

  // Another caller: the second block's faces split the first one.
  BOPAlgo_Splitter splitter;
  splitter.AddArgument(blocks[1].rounded);
  splitter.AddTool(blocks[2].rounded);
  splitter.Perform();
  CHECK(!splitter.HasErrors());
  CHECK(port::count_of(splitter.Shape(), TopAbs_SOLID) == 2);
  CHECK_NEAR_TOL(port::volume_of(splitter.Shape()), port::volume_of(blocks[1].rounded), 1.0e-6);
}

// Walls that lean by 0.05: the other flat wall with the free-form ones.
void test_leaning_walls() {
  const std::vector<Block> blocks = blocks_of_wedge(0.05);
  if (blocks.size() != 4) {
    return;
  }
  check_pair("leaning, 0 and 3", blocks[0], blocks[3], 5.0, 13.0);
  check_pair("leaning, 1 and 3", blocks[1], blocks[3], 5.0, 13.0);
}

// A second geometry: a cylinder as the end face, and two bowed walls that cross each
// other at the far end, each a loft of its own.
void check_crossing_walls(double radius, double depth) {
  const gp_Pnt inside(12.0, 0.0, -3.0);
  const Surface end = new Geom_RectangularTrimmedSurface(
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(15.5, 0.0, -radius), gp_Dir(0, 1, 0), gp_Dir(0, 0, 1)), radius),
      -60.0 / radius, 60.0 / radius, -60.0, 60.0);
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-5.7, -6.8, -20.3), gp_Pnt(36.7, 6.8, 5.7)).Shape();
  std::vector<Block> blocks;
  for (const double sign : {1.0, -1.0}) {
    BRepOffsetAPI_ThruSections loft(false, false);
    for (const double z : {4.0, -9.0, -22.0}) {
      const occ::handle<NCollection_HArray1<gp_Pnt>> at = new NCollection_HArray1<gp_Pnt>(1, 5);
      for (int i = 0; i < 5; ++i) {
        const double t = i / 4.0;
        const double half = (depth * (1.0 - t) + 0.03 + 0.3 * t * (1.0 - t)) * (1.0 - 0.012 * z);
        at->SetValue(i + 1, gp_Pnt(-1.0 + 32.0 * t, sign * half, z));
      }
      GeomAPI_Interpolate curve(at, false, 1.0e-9);
      curve.Perform();
      loft.AddWire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(curve.Curve()).Edge()).Wire());
    }
    loft.Build();
    const TopExp_Explorer face(loft.Shape(), TopAbs_FACE);
    const Surface wall = BRep_Tool::Surface(TopoDS::Face(face.Current()));
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    wall->Bounds(u0, u1, v0, v1);
    blocks.push_back(block_of(box, run_on(wall, u0, u1, v0, v1), end, inside));
  }
  char what[80];
  std::snprintf(what, sizeof what, "end of radius %g, walls %g from the middle", radius, depth);
  check_pair(what, blocks[0], blocks[1], 5.0, 30.0);
}

void test_cylinder_as_the_end_face() {
  check_crossing_walls(4000.0, 1.1);
  check_crossing_walls(4000.0, 1.0);
}

// Other radii: with 50 the point on the end face is found to 1e-12 and nothing has
// changed, with 100000 its digits end at 2e-11.
void test_radii_of_the_end_face() {
  check_crossing_walls(50.0, 1.1);
  check_crossing_walls(100000.0, 1.1);
}

} // namespace

MITCAD_PORT_TEST("8392", test_reported_blocks);
MITCAD_PORT_TEST("8392", test_leaning_walls);
MITCAD_PORT_TEST("8392", test_cylinder_as_the_end_face);
MITCAD_PORT_TEST("8392", test_radii_of_the_end_face);
