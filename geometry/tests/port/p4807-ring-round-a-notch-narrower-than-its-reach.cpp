// SPDX-License-Identifier: MIT
// Port patch 4807 (mitcad#4807, follow-up of mitcad#4662; the stress item
// S3418 with its notch half a turn from the torus's seam): the offset inside
// of a solid with no face removed (the cavity of a closed shell) where the
// section of a notch's offset wall with a torus's offset closes on itself in
// several pieces.
//
// A torus about Z (centre circle 60 across, tube 16) cut flat at Z = -3.2,
// with a notch through the cut: a cylinder of radius 0.95 standing on it,
// its axis at X = -37.988, Y = -0.9499 (its centre on the circle of radius
// 38, its side 0.08 micrometres across the meridian at -X), the faces on one
// surface unified, as MitCad's booleans leave them (one face of the notch on
// a part of the cylinder). The cylinder starts its period (its x axis) facing
// the torus's axis ("toward", as a notch cut at -X by a cylinder whose x axis
// is +X) or away from it ("away"): the same points.
//
// The offset 0.96 inside (BRepOffset_MakeOffset, Skin, tolerance 1e-6, sharp
// joins, no complete intersection, as MitCad's Shell builds its cavity): the
// notch's offset wall (radius 1.91) meets the torus's offset (tube 7.04) in a
// closed curve, which the section of the two faces' offsets gives in pieces
// split where the cylinder starts its period. Facing the axis, the split
// falls at the curve's highest and lowest points: three pieces, all within
// the reach the ring rule (port patch 4470) keeps (the nearest piece's
// distance plus twice the offset) of the notch's edge on the torus, so the
// whole ring stayed the image of that edge, the torus's offset found no end
// of the image to start from, and the offset was not done (the offset faces'
// edges cannot be extended). Facing away, the section was one closed piece
// and the offset was done. The patch keeps, where the reach keeps the whole
// ring, the run of pieces between those nearest to the edge's two ends.
//
// Each body: done, one closed shell, valid as a solid, its volume that of
// the other body's offset within 1e-6 of it. Before the patch "toward" was
// not done.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Builder.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// The cut torus with its notch, the notch's cylinder's x axis along `x`;
// null where a boolean fails.
TopoDS_Shape notched(const gp_Dir& x) {
  const gp_Dir z(0.0, 0.0, 1.0);
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), z, gp_Dir(1.0, 0.0, 0.0)), 30.0, 8.0).Shape();
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-40.0, -40.0, -3.2), 80.0, 80.0, 20.0).Shape();
  BRepAlgoAPI_Common common(torus, box);
  CHECK(common.IsDone() && !common.HasErrors());
  if (!common.IsDone() || common.HasErrors()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape notch =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-37.98812511852352, -0.94992103850926246, -4.0), z, x), 0.95, 8.0)
          .Shape();
  BRepAlgoAPI_Cut cut(common.Shape(), notch);
  CHECK(cut.IsDone() && !cut.HasErrors());
  if (!cut.IsDone() || cut.HasErrors()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(cut.Shape());
  unify.Build();
  // The torus's face, the flat face, the notch's wall.
  std::printf("  the body: %d faces\n", port::count_of(unify.Shape(), TopAbs_FACE));
  CHECK(port::count_of(unify.Shape(), TopAbs_FACE) >= 3);
  return unify.Shape();
}

// The offset `wall` inside with no face removed, as a solid; null where it
// is not done.
TopoDS_Shape cavity(const TopoDS_Shape& body, double wall) {
  if (body.IsNull()) {
    return TopoDS_Shape();
  }
  TopoDS_Shape shape;
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(body, -wall, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape();
    if (!maker.IsDone()) {
      std::printf("the offset is not done (error %d)\n", static_cast<int>(maker.Error()));
      return TopoDS_Shape();
    }
    shape = maker.Shape();
  } catch (const Standard_Failure& failure) {
    std::printf("the offset raised: %s\n", failure.what());
    return TopoDS_Shape();
  }
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  int shells = 0;
  for (TopExp_Explorer it(shape, TopAbs_SHELL); it.More(); it.Next()) {
    builder.Add(solid, it.Current());
    ++shells;
  }
  CHECK(shells == 1);
  return shells == 1 ? TopoDS_Shape(solid) : TopoDS_Shape();
}

void test_notch_cylinder_starting_its_period_toward_the_axis() {
  std::printf("the notch's cylinder starting its period toward the torus's axis\n");
  const TopoDS_Shape toward = cavity(notched(gp_Dir(1.0, 0.0, 0.0)), 0.96);
  std::printf("and away from it\n");
  const TopoDS_Shape away = cavity(notched(gp_Dir(-1.0, 0.0, 0.0)), 0.96);
  CHECK(!toward.IsNull());
  CHECK(!away.IsNull());
  if (toward.IsNull() || away.IsNull()) {
    return;
  }
  CHECK(port::valid(toward));
  CHECK(port::valid(away));
  const double volume = port::volume_of(toward);
  const double expected = port::volume_of(away);
  std::printf("  the volume %.6f, with the period away from the axis %.6f\n", volume, expected);
  CHECK(std::abs(volume - expected) < 1.0e-6 * expected);
  // The inside of the tube less the wall: well under the body's 28330.
  CHECK(std::abs(expected - 20508.97) < 0.01);
}

} // namespace

MITCAD_PORT_TEST("4807", test_notch_cylinder_starting_its_period_toward_the_axis);
