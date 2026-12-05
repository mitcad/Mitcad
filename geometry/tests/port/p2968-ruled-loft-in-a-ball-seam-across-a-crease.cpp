// SPDX-License-Identifier: MIT
// Port patch 2968 (mitcad#2968, the acid tests' acid-9 stage 5): where two
// offset faces meet along several edges (a crease split where a sphere's
// seam crosses it), the branch of their intersection found again with the
// second edge is added only where it does not run along the piece the pair
// has already.
//
// A ruled loft from a 40 x 40 square at z 0 to the same square turned 45
// degrees about z at z 100 (four twisted faces), cut by a ball of radius 55
// centred at (0, 0, 50), which trims its eight corners; the faces on the
// same surface merged. Offset 1 inside with sharp joins (the intersection),
// as the cavity of MitCad's Shell calls it (tolerance 1e-6). The ball's
// seam is turned about z: at 0 and 10 degrees it crosses the edge between a
// twisted face and the ball's patch at the top corner on +x, before not
// done (both pieces of the branch kept, overlapping, and neither offset
// face got a loop); at 20 degrees it crosses no edge, at -10 the other
// twisted face's edge (done before and now).
// Expected for every turn: done, one valid closed shell of 14 faces, the
// faces of the offset 1 from the body, and the same volume for every turn
// (the same body).

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kWall = 1.0;

// The ruled loft between the squares.
TopoDS_Shape tower() {
  const double h = 20.0 * std::sqrt(2.0);
  BRepBuilderAPI_MakePolygon bottom(gp_Pnt(20, 20, 0), gp_Pnt(-20, 20, 0), gp_Pnt(-20, -20, 0), gp_Pnt(20, -20, 0),
                                    true);
  BRepBuilderAPI_MakePolygon top(gp_Pnt(0, h, 100), gp_Pnt(-h, 0, 100), gp_Pnt(0, -h, 100), gp_Pnt(h, 0, 100), true);
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(bottom.Wire());
  loft.AddWire(top.Wire());
  loft.Build();
  return loft.IsDone() ? loft.Shape() : TopoDS_Shape();
}

// The loft cut by the ball, its seam turned `degrees` about z, faces on
// the same surface merged; null where the boolean fails.
TopoDS_Shape body(double degrees) {
  const TopoDS_Shape loft = tower();
  if (loft.IsNull()) {
    return TopoDS_Shape();
  }
  const double a = degrees * kPi / 180.0;
  const gp_Ax2 frame(gp_Pnt(0, 0, 50), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0));
  BRepAlgoAPI_Common common(loft, BRepPrimAPI_MakeSphere(frame, 55.0).Shape());
  if (!common.IsDone() || common.HasErrors()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(common.Shape());
  unify.Build();
  return unify.Shape();
}

// The body offset 1 inside, sharp joins; null where not done.
TopoDS_Shape offset_of(const char* label, const TopoDS_Shape& shape) {
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(shape, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", label, failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s: the offset not done: error %d\n", label, static_cast<int>(maker.Error()));
    return TopoDS_Shape();
  }
  return maker.Shape();
}

// The offset of the body with the ball's seam turned `degrees`, checked;
// its volume (0 where it failed).
double check_turned(double degrees) {
  char label[64];
  std::snprintf(label, sizeof label, "seam at %g degrees", degrees);
  const TopoDS_Shape shape = body(degrees);
  CHECK(!shape.IsNull());
  CHECK(port::valid(shape));
  if (shape.IsNull()) {
    return 0.0;
  }
  CHECK(port::count_of(shape, TopAbs_FACE) == 14);
  const TopoDS_Shape result = offset_of(label, shape);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return 0.0;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == 14);
  // Every face of the offset 1 from the body's faces.
  for (TopExp_Explorer faces(result, TopAbs_FACE); faces.More(); faces.Next()) {
    BRepExtrema_DistShapeShape distance(faces.Current(), shape);
    CHECK(distance.IsDone());
    if (!distance.IsDone()) {
      continue;
    }
    if (std::abs(distance.Value() - kWall) > 1e-4) {
      std::fprintf(stderr, "%s: a face of the offset %.6f mm from the body\n", label, distance.Value());
    }
    CHECK(std::abs(distance.Value() - kWall) <= 1e-4);
  }
  const double v = std::abs(port::volume_of(result));
  std::printf("%s: %.4f mm3\n", label, v);
  return v;
}

void test_ball_seam_across_a_crease_offset_inside() {
  const double crossing = check_turned(0.0);
  const double crossing_further = check_turned(10.0);
  const double clear = check_turned(20.0);
  const double other_side = check_turned(-10.0);
  CHECK(clear > 1.0e5);
  // The same body every time: the same volume (within 1e-5 of it).
  for (const double v : {crossing, crossing_further, other_side}) {
    CHECK(std::abs(v - clear) <= 1e-5 * clear);
  }
}

} // namespace

MITCAD_PORT_TEST("2968", test_ball_seam_across_a_crease_offset_inside);
