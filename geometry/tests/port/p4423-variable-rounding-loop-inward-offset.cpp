// SPDX-License-Identifier: MIT
// Port patch 4423 (mitcad#4423, follow-up of mitcad#4393): the inward offset
// of a block whose top edge loop is rounded with a variable radius, as
// MitCad's Shell hollows it with no face removed (BRepOffset_MakeOffset,
// the intersection join, Skin, tolerance 1e-6). Each top edge is rounded r1
// at its ends and r2 at its middle (OCCT's law through the three radii,
// BRepFilletAPI_MakeFillet::Add with radii at parameters 0, 0.5 and 1, the
// fillet parameters of OCCT's DRAW commands). Before the patch every
// variable case failed with BRepOffset_UnknownError (no shell closed):
// - the offset of a rounding's tangential edge on the planar face beside it
//   has a B-spline 3D curve bounded where the edge ends; its extension past
//   the bounds made BRepLib::SameParameter slip its curves on the faces
//   along it by up to 1.05 mm (its tolerance), and three corners of the
//   offset were fused into one vertex of 1.29 mm;
// - at the loop's corners the roundings' offsets touch the offsets of the
//   faces they are tangent to 0.0007 mm apart on the offsets' common edge
//   (the radii vary at different rates there), so the corner's images
//   stayed apart and the roundings' section ended beside the other
//   rounding's tangential edge;
// - BRepAlgo_Loop took the short rounding's wire as open: its ends 0.0007
//   mm apart lay 2.36 parameter units apart on the offset, which runs about
//   3300 units per mm across.
//
// The bodies: the plate 1000 x 200 x 1 (0.28 / 0.56, offset 0.24 inside),
// the block 4 x 3 x 2 (0.21 / 0.42, offset 0.18), the plate with one edge
// rounded; done, valid, a shell of the body's faces' offsets (10, 10 and 7
// faces), its volume (103676, 15.68 and 103699 mm3 in the OCCT lab), its
// tolerances below 0.01 mm, and the wall between the body's faces and the
// offset's the offset within 0.01 mm. The plate's loop rounded 0.28 through
// the same law (done before the patch as well) is kept as a guard.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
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

// The block (corner x, y, z 0, length l, width w, height h), its top edges
// (or, with `left_only`, only the one at its smallest x) rounded r1 at their
// ends and r2 at their middle; a null shape when the fillet fails.
TopoDS_Shape rounded_block(double x, double y, double l, double w, double h, double r1, double r2,
                           bool left_only = false) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(x, y, 0.0), l, w, h).Shape();
  BRepFilletAPI_MakeFillet fillet(box);
  // (OCCT's DRAW commands' fillet parameters: the lab's figures)
  fillet.SetParams(1e-2, 1e-4, 1e-5, 1e-4, 1e-5, 1e-3);
  fillet.SetContinuity(GeomAbs_C1, 1e-2);
  const std::vector<TopoDS_Edge> top =
    port::edges_where(box, [h](const gp_Pnt& p) { return std::abs(p.Z() - h) < 1e-6; });
  CHECK(top.size() == 4);
  for (const TopoDS_Edge& edge : top) {
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    if (left_only && std::abs(curve->Value(0.5 * (first + last)).X() - x) > 1e-6) {
      continue;
    }
    NCollection_Array1<gp_Pnt2d> radii(1, 3);
    radii(1) = gp_Pnt2d(0.0, r1);
    radii(2) = gp_Pnt2d(0.5, r2);
    radii(3) = gp_Pnt2d(1.0, r1);
    fillet.Add(radii, edge);
  }
  return port::built(fillet, "the variable rounding of the top loop");
}

// The smallest distance between the faces of a and those of b (as compounds
// of faces: no inside of a solid).
double faces_apart(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRep_Builder builder;
  TopoDS_Compound faces[2];
  for (int k = 0; k < 2; ++k) {
    builder.MakeCompound(faces[k]);
    for (TopExp_Explorer it(k == 0 ? a : b, TopAbs_FACE); it.More(); it.Next()) {
      builder.Add(faces[k], it.Current());
    }
  }
  BRepExtrema_DistShapeShape distance(faces[0], faces[1]);
  return distance.IsDone() ? distance.Value() : -1.0;
}

void check_inward(const TopoDS_Shape& body, double wall, int faces, double volume, double volume_tolerance,
                  const char* what) {
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  BRepOffsetAPI_MakeOffsetShape maker;
  try {
    OCC_CATCH_SIGNALS
    maker.PerformByJoin(body, -wall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", what, failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s: the offset is not done (error %d)\n", what, static_cast<int>(maker.MakeOffset().Error()));
    return;
  }
  const TopoDS_Shape offset = maker.Shape();
  const int count = port::count_of(offset, TopAbs_FACE);
  const double got = std::abs(port::volume_of(offset));
  const double tolerance = port::max_tolerance(offset);
  const double apart = faces_apart(body, offset);
  std::printf("%s: valid %d, %d faces, volume %.2f, largest tolerance %.3g, wall %.4f\n", what,
              port::valid(offset) ? 1 : 0, count, got, tolerance, apart);
  CHECK(port::valid(offset));
  CHECK(count == faces);
  CHECK(std::abs(got - volume) <= volume_tolerance);
  CHECK(tolerance < 0.01);
  CHECK(std::abs(apart - wall) <= 0.01);
}

void test_plate_loop() {
  check_inward(rounded_block(-500.0, -100.0, 1000.0, 200.0, 1.0, 0.28, 0.56), 0.24, 10, 103676.0, 2.0,
               "the plate's loop 0.28 / 0.56, 0.24 inside");
}

void test_block_loop() {
  check_inward(rounded_block(-2.0, -1.5, 4.0, 3.0, 2.0, 0.21, 0.42), 0.18, 10, 15.68, 0.02,
               "the block's loop 0.21 / 0.42, 0.18 inside");
}

void test_plate_one_edge() {
  check_inward(rounded_block(-500.0, -100.0, 1000.0, 200.0, 1.0, 0.28, 0.56, true), 0.24, 7, 103699.0, 2.0,
               "the plate's short edge 0.28 / 0.56, 0.24 inside");
}

void test_plate_loop_constant() {
  check_inward(rounded_block(-500.0, -100.0, 1000.0, 200.0, 1.0, 0.28, 0.28), 0.24, 10, 103700.0, 2.0,
               "the plate's loop 0.28 through the law, 0.24 inside");
}

} // namespace

MITCAD_PORT_TEST("4423", test_plate_loop);
MITCAD_PORT_TEST("4423", test_block_loop);
MITCAD_PORT_TEST("4423", test_plate_one_edge);
MITCAD_PORT_TEST("4423", test_plate_loop_constant);
