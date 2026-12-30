// SPDX-License-Identifier: MIT
// Port patch 7596 (mitcad#7596, follow-up of mitcad#7359): the sharp inward
// offset of a face that runs out to a tip. A box with a flat chamfer along one
// top edge, its legs widest at the edge's end and 0 further along it: a face of
// three corners, whose two long sides meet in the tip.
//
// The chamfer's offset is there only where its legs are wider than (4 - 2
// sqrt 2) / 2 of the offset's depth, 1.17 for 2. With narrower legs the whole
// of it vanishes and the offset is the smaller box alone; with wider ones a
// part of it stays. Both volumes are exact.
//
// The case the patch was made for, the time the offset of a modelled thread
// takes, is geometry.shell_threaded_hole's.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kDepth = 2.0;   // of the offset
constexpr double kLength = 30.0; // of the chamfer along its edge

// The box 40 x 40 x 30 with the chamfer along its top edge at X = 0, the legs
// `legs` at Y = 0 and 0 at Y = 30; null where it cannot be made.
TopoDS_Shape chamfered_box(double legs) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(40.0, 40.0, 30.0).Shape();
  // the chamfer's plane, its normal into the box
  const gp_Dir normal(kLength, legs, -kLength);
  const gp_Pln plane(gp_Pnt(0.0, kLength, 30.0), normal);
  const TopoDS_Shape tool =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(plane, -100.0, 100.0, -100.0, 100.0).Face(), gp_Vec(normal) * -10.0)
          .Shape();
  BRepAlgoAPI_Cut cut(box, tool);
  if (!cut.IsDone() || cut.HasErrors()) {
    return TopoDS_Shape();
  }
  const TopExp_Explorer solid(cut.Shape(), TopAbs_SOLID);
  return solid.More() ? solid.Current() : TopoDS_Shape();
}

// The body's sharp offset inside; null where it is not done or raises.
TopoDS_Shape offset_inside(const TopoDS_Shape& body) {
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(body, -kDepth, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape();
    if (maker.IsDone()) {
      return maker.Shape();
    }
    std::printf("  not done (error %d)\n", static_cast<int>(maker.Error()));
  } catch (const Standard_Failure& failure) {
    std::printf("  the offset raised: %s\n", failure.what());
  }
  return TopoDS_Shape();
}

void check_offset(double legs, int faces) {
  std::printf("legs of %.1f\n", legs);
  const TopoDS_Shape body = chamfered_box(legs);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 7);
  const TopoDS_Shape result = offset_inside(body);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == faces);
  // The smaller box less the corner the chamfer's plane, 2 further in, still
  // cuts off it: legs of reach / 30 and a length of reach / legs.
  const double reach =
      kDepth * std::sqrt(2.0 * kLength * kLength + legs * legs) - 2.0 * kLength * kDepth + legs * (kLength - kDepth);
  const double corner = reach > 0.0 ? reach * reach * reach / (6.0 * kLength * kLength * legs) : 0.0;
  const double expected = 36.0 * 36.0 * 26.0 - corner;
  const double volume = std::abs(port::volume_of(result));
  std::printf("  %d faces, the volume %.4f, expected %.4f\n", port::count_of(result, TopAbs_FACE), volume, expected);
  CHECK(std::abs(volume - expected) < 1.0e-3);
}

// The whole chamfer vanishes: the smaller box alone.
void test_chamfer_that_vanishes_to_its_tip() { check_offset(1.0, 6); }

// Its wide end stays.
void test_chamfer_whose_wide_end_stays() { check_offset(2.0, 7); }

} // namespace

MITCAD_PORT_TEST("7596", test_chamfer_that_vanishes_to_its_tip);
MITCAD_PORT_TEST("7596", test_chamfer_whose_wide_end_stays);
