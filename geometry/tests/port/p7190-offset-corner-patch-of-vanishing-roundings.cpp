// SPDX-License-Identifier: MIT
// Port patch 7190 (mitcad#7190): the offset inwards of a body whose edges are
// rounded by less than the offset, past the patches where three roundings
// meet. The roundings vanish (patch 0100); a patch on a sphere has no offset
// once turned inside out, but one on another surface was never judged and
// kept its offset, turned inside out, among the strips that vanished.
//
// The body is a box 40 x 30 x 20 with every edge rounded 1, its faces converted
// to B-splines, so that its eight corner patches lie on no sphere. Offset 2
// inside with sharp joins it is the sharp box 36 x 26 x 16, six faces: without
// the patch it had ten faces and 15014.3 mm3. Hollowed
// 2 inside with its top removed, sharp and arc joins, the inside is the sharp
// box 36 x 26 x 18.
//
// Setback corners, whose patches also border the faces between the roundings,
// are in geometry.shell_scalloped_pot_every_edge_rounded.

#include <cmath>
#include <cstdio>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>

#include "port_test.hpp"

namespace {

constexpr double kLength = 40.0;
constexpr double kWidth = 30.0;
constexpr double kHeight = 20.0;
constexpr double kWall = 2.0;
constexpr double kInsideArea = (kLength - 2.0 * kWall) * (kWidth - 2.0 * kWall);

TopoDS_Shape rounded_box() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(kLength, kWidth, kHeight).Shape();
  const TopoDS_Shape round = port::rounded(box, port::edges_where(box, [](const gp_Pnt&) { return true; }), 1.0);
  CHECK(port::valid(round));
  CHECK(port::count_of(round, TopAbs_FACE) == 26);
  BRepBuilderAPI_NurbsConvert convert(round);
  return convert.Shape();
}

void test_offset_inside() {
  const TopoDS_Shape body = rounded_box();
  CHECK(port::valid(body));
  BRepOffsetAPI_MakeOffsetShape maker;
  try {
    OCC_CATCH_SIGNALS
    maker.PerformByJoin(body, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the offset raised '%s'\n", failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return;
  }
  const TopoDS_Shape& inside = maker.Shape();
  const double volume = std::abs(port::volume_of(inside));
  std::printf("inside: %d faces, volume %.4f\n", port::count_of(inside, TopAbs_FACE), volume);
  CHECK(port::valid(inside));
  CHECK(port::count_of(inside, TopAbs_FACE) == 6);
  CHECK(std::abs(volume - kInsideArea * (kHeight - 2.0 * kWall)) < 1e-3);
}

void check_top_removed(const char* what, GeomAbs_JoinType join) {
  const TopoDS_Shape body = rounded_box();
  NCollection_List<TopoDS_Shape> removed;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(f.Current(), box, false, false);
    double x0, y0, z0, x1, y1, z1;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z0 > kHeight - 1e-3) {
      removed.Append(f.Current());
    }
  }
  CHECK(removed.Extent() == 1);
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, removed, -kWall, 1e-6, BRepOffset_Skin, false, false, join);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the thick solid raised '%s'\n", what, failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return;
  }
  const TopoDS_Shape& wall = maker.Shape();
  const double volume = port::volume_of(wall);
  std::printf("%s: %d faces, volume %.4f\n", what, port::count_of(wall, TopAbs_FACE), volume);
  CHECK(port::valid(wall));
  CHECK(port::count_of(wall, TopAbs_SOLID) == 1);
  CHECK(port::count_of(wall, TopAbs_FACE) == 31);
  CHECK(std::abs(volume - (port::volume_of(body) - kInsideArea * (kHeight - kWall))) < 1e-2);
}

void test_top_removed_sharp() { check_top_removed("sharp joins", GeomAbs_Intersection); }

void test_top_removed_arc() { check_top_removed("arc joins", GeomAbs_Arc); }

} // namespace

MITCAD_PORT_TEST("7190", test_offset_inside);
MITCAD_PORT_TEST("7190", test_top_removed_sharp);
MITCAD_PORT_TEST("7190", test_top_removed_arc);
