// SPDX-License-Identifier: MIT
// Port patch 8386 (W-386): the inward offset of a block whose top edges are rounded
// with a radius that varies, by a wall nearly as thick as the least radius.
//
// At a corner two roundings meet in a crease that fades out at the top. The offsets'
// section was looked for in planes across that crease, some of which have no point of
// it, and the search ran off the surface to where the offset has no normal: "GeomAdaptor_Surface::
// EvalD1: evaluation failed". Whether it is looked for there at all hangs on the last
// digits of the radius: 0.28 (patch 4423's own body) was built and 0.280003 was not.
//
// Each offset is one valid shell of 10 faces, the wall away from the body, with the
// calculated volume: the smaller block less what its roundings take off, whose radius
// at each place is the body's there less the wall.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

struct Block {
  double length, width, height;
  double middle; // the radius at the middle of each edge
};

constexpr Block kPlate{1000.0, 200.0, 1.0, 0.56};
constexpr Block kNarrow{1000.0, 150.0, 1.5, 0.6};
constexpr Block kLarge{2000.0, 300.0, 2.0, 0.9};
constexpr Block kSmall{4.0, 3.0, 2.0, 0.42};

TopoDS_Shape rounded(const Block& block, double radius) {
  const TopoDS_Shape box =
      BRepPrimAPI_MakeBox(gp_Pnt(-0.5 * block.length, -0.5 * block.width, 0.0), block.length, block.width, block.height)
          .Shape();
  BRepFilletAPI_MakeFillet fillet(box);
  const double top = block.height;
  for (const TopoDS_Edge& edge : port::edges_where(box, [top](const gp_Pnt& p) { return std::abs(p.Z() - top) < 1e-6; })) {
    NCollection_Array1<gp_Pnt2d> radii(1, 3);
    radii(1) = gp_Pnt2d(0.0, radius);
    radii(2) = gp_Pnt2d(0.5, block.middle);
    radii(3) = gp_Pnt2d(1.0, radius);
    fillet.Add(radii, edge);
  }
  return port::built(fillet, "the variable rounding of the top edges");
}

// The volume of the block, `wall` smaller all round, less its roundings, each of the
// radius of the body's at that place less the wall. Two roundings overlap at a corner by less
// than the cube of the radius there.
double calculated(const Block& block, const TopoDS_Shape& body, double wall) {
  double volume = (block.length - 2.0 * wall) * (block.width - 2.0 * wall) * (block.height - 2.0 * wall);
  const double corner = 1.0 - std::atan(1.0);
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const auto spline = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(TopoDS::Face(it.Current())));
    if (spline.IsNull()) {
      continue;
    }
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    spline->Bounds(u0, u1, v0, v1);
    // (its parameter v is the way along the edge, the edge in the middle of its range)
    const double along = 0.5 * (v0 + v1) > 0.25 * (block.length + block.width) ? block.length : block.width;
    constexpr int kSteps = 2000;
    const double step = (along - 2.0 * wall) / kSteps;
    for (int i = 0; i < kSteps; ++i) {
      const double v = wall + (i + 0.5) * step;
      const double own = spline->Value(u0, v).Distance(spline->Value(u1, v)) / std::sqrt(2.0) - wall;
      volume -= corner * own * own * step;
    }
  }
  return volume;
}

double apart(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRep_Builder builder;
  TopoDS_Compound faces[2];
  for (int k = 0; k < 2; ++k) {
    builder.MakeCompound(faces[k]);
    for (TopExp_Explorer it(k == 0 ? a : b, TopAbs_FACE); it.More(); it.Next()) {
      builder.Add(faces[k], it.Current());
    }
  }
  const BRepExtrema_DistShapeShape distance(faces[0], faces[1]);
  return distance.IsDone() ? distance.Value() : -1.0;
}

void check_inward(const Block& block, double radius, double wall, GeomAbs_JoinType join) {
  std::printf("%g x %g x %g rounded %.6f, %.2f inside, %s: ", block.length, block.width, block.height, radius, wall,
              join == GeomAbs_Arc ? "rounded" : "sharp");
  const TopoDS_Shape body = rounded(block, radius);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  const double wanted = calculated(block, body, wall);
  BRepOffsetAPI_MakeOffsetShape maker;
  try {
    OCC_CATCH_SIGNALS
    maker.PerformByJoin(body, -wall, 1e-6, BRepOffset_Skin, false, false, join);
  } catch (const Standard_Failure& failure) {
    std::printf("raised '%s'\n", failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::printf("not done, error %d\n", static_cast<int>(maker.MakeOffset().Error()));
    return;
  }
  const TopoDS_Shape offset = maker.Shape();
  const double volume = std::abs(port::volume_of(offset));
  const double distance = apart(body, offset);
  std::printf("valid %d, %d faces, volume %.4f of %.4f, wall %.5f, tolerance %.2g\n", port::valid(offset) ? 1 : 0,
              port::count_of(offset, TopAbs_FACE), volume, wanted, distance, port::max_tolerance(offset));
  std::fflush(stdout);
  CHECK(port::valid(offset));
  CHECK(port::count_of(offset, TopAbs_FACE) == 10);
  CHECK(std::abs(volume - wanted) <= 3e-5 * wanted);
  CHECK(std::abs(distance - wall) <= 0.01);
  CHECK(port::max_tolerance(offset) < 0.01);
}

// The reported plate: the radius of patch 4423, and beside it.
void test_plate_with_a_wall_nearly_as_thick_as_the_radius() {
  for (const double radius : {0.28, 0.280003, 0.2801}) {
    check_inward(kPlate, radius, 0.24, GeomAbs_Intersection);
  }
}

// Thinner walls of one plate: 0.05 and 0.15 were built before, 0.2 was not.
void test_plate_with_thinner_walls() {
  for (const double wall : {0.05, 0.15, 0.2}) {
    check_inward(kPlate, 0.280003, wall, GeomAbs_Intersection);
  }
}

// Other plates, and a small block at whose corners no crease fades out.
void test_other_blocks() {
  check_inward(kNarrow, 0.3, 0.26, GeomAbs_Intersection);
  check_inward(kNarrow, 0.3001, 0.26, GeomAbs_Intersection);
  check_inward(kLarge, 0.450003, 0.39, GeomAbs_Intersection);
  check_inward(kSmall, 0.21, 0.18, GeomAbs_Intersection);
}

// The other join looks along the crease as well.
void test_rounded_join() {
  for (const double radius : {0.28, 0.280003}) {
    check_inward(kPlate, radius, 0.24, GeomAbs_Arc);
  }
}

} // namespace

MITCAD_PORT_TEST("8386", test_plate_with_a_wall_nearly_as_thick_as_the_radius);
MITCAD_PORT_TEST("8386", test_plate_with_thinner_walls);
MITCAD_PORT_TEST("8386", test_other_blocks);
MITCAD_PORT_TEST("8386", test_rounded_join);
