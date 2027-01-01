// SPDX-License-Identifier: MIT
// A cut of the wall between two pockets (mitcad#4015). A block 40 x 20 x 15
// with two pockets 14 x 10, 12 deep, either side of a wall 1.5 mm thick;
// the cut's profile is the wall's footprint, its sides on the pockets'
// walls, one of them turned by 1.3 micrometres into the wall at one end (an
// imported design's projected outline lies so on the walls it was projected
// from; the file's own modeller takes it as lying on them). The exact cut
// kept the wall's face twice, a wall of no thickness in the space it cut
// away: the volume right, 16 faces and 240 mm2 more area instead of 11
// faces. Such a result is now taken as one that lost the classification of
// that space (geometry/src/boolean.cpp, bounds_no_material) and is made
// again with the smallest fuzzy value that leaves none, as a cut that lost
// a section is: the plain cut and the importer's cut within a tolerance
// both give the one pocket the two make together. So is a cut whose side lies
// evenly 1e-6 mm from the pocket's wall (W-168): the kernel tells the two faces
// apart, and the skin between them was kept as a wall.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"

namespace {

namespace g = mitcad::geometry;

constexpr double kWall = 1.5;           // the wall between the pockets
constexpr double kTurn = 1.3e-6;        // how far the cut's side is turned
constexpr double kAside = 1.0e-6;       // how far the cut's side lies from the wall, evenly
constexpr double kVolume = 8460.0;      // the block less the one pocket 29.5 x 10 x 12
constexpr double kArea = 4348.0;        // that pocketed block's area
constexpr int kFaces = 11;              // its faces: the block's 6, the pocket's 5

// The block with its two pockets, their faces merged.
TopoDS_Shape pocketed() {
  const double half = kWall / 2.0;
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -10.0, 0.0), 40.0, 20.0, 15.0).Shape();
  const TopoDS_Shape left = BRepPrimAPI_MakeBox(gp_Pnt(-half - 14.0, -5.0, 3.0), 14.0, 10.0, 13.0).Shape();
  const TopoDS_Shape right = BRepPrimAPI_MakeBox(gp_Pnt(half, -5.0, 3.0), 14.0, 10.0, 13.0).Shape();
  const TopoDS_Shape one = BRepAlgoAPI_Cut(block, left).Shape();
  const TopoDS_Shape both = BRepAlgoAPI_Cut(one, right).Shape();
  ShapeUpgrade_UnifySameDomain merge(both);
  merge.Build();
  return merge.Shape();
}

// The wall's footprint from y -5 to 5, its side x = +half moved by `aside`
// and turned by `turn` at y = 5 (both towards -x for a positive one, into the
// wall), extruded from the pockets' floor (z 3) to the top.
TopoDS_Shape wall_tool(double turn, double aside) {
  const double half = kWall / 2.0;
  const double side = half - aside;
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(-half, -5.0, 3.0), gp_Pnt(side, -5.0, 3.0), gp_Pnt(side - turn, 5.0, 3.0),
                                     gp_Pnt(-half, 5.0, 3.0), true);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 12.0)).Shape();
}

int face_count(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The cut of the wall with the tool turned by `turn` and moved by `aside`,
// within `within` (0: the plain cut): one valid piece, the one pocket.
void cut_once(double turn, double aside, double within) {
  const g::Shape target(pocketed());
  const g::Shape tool(wall_tool(turn, aside));
  const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {&target}, tool, within);
  CHECK(cut.touched == std::vector<bool>{true});
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const TopoDS_Shape& result = cut.pieces.front().shape->occt();
  CHECK(BRepCheck_Analyzer(result).IsValid());
  GProp_GProps volume;
  BRepGProp::VolumeProperties(result, volume);
  GProp_GProps area;
  BRepGProp::SurfaceProperties(result, area);
  const int faces = face_count(result);
  std::printf("turn %g aside %g within %g: volume %.6f area %.6f faces %d\n", turn, aside, within, volume.Mass(),
              area.Mass(), faces);
  CHECK(std::abs(volume.Mass() - kVolume) < 1e-3);
  // (A wall of no thickness kept adds 2 x 120 mm2.)
  CHECK(std::abs(area.Mass() - kArea) < 1e-2);
  CHECK(faces == kFaces);
}

// The tool's sides exactly on the walls (as before), one turned into the
// wall by 1.3e-6 mm, and one 1e-6 mm inside it all along: the plain cut and
// the importer's cut within 0.01 mm.
void test_cut_of_the_wall() {
  for (const double within : {0.0, 0.01}) {
    cut_once(0.0, 0.0, within);
    cut_once(kTurn, 0.0, within);
    cut_once(0.0, kAside, within);
  }
}

} // namespace

MITCAD_BUNDLED_TEST(cut_wall_between_pockets) {
  test::guarded("test_cut_of_the_wall", test_cut_of_the_wall);
  if (test::failures == 0) {
    std::puts("test_cut_wall_between_pockets: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
