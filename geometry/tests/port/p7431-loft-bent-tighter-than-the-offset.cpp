// SPDX-License-Identifier: MIT
// Port patch 7431 (mitcad#7431, follow-up of mitcad#6614): the sharp inward
// offset of a loft from an ellipse up to a circle, which bends tighter than the
// offset is deep at the two ends of the ellipse.
//
// The loft's offset folds over itself there. Each fold starts on its section
// with the bottom's offset, which crosses itself, and ends inside the face in a
// smooth stretch of the loft. (The other body, p6614's plate of 56 x 24 x 3,
// folds where a line of its outline runs into an arc.) The patch cuts the folds
// away along the curve in which the offset crosses itself, and parts the face
// from the tip of that curve on to its top.
//
// Without the patch the offset 2 inside came back as done with three faces and
// was not valid: the section still had its two loops.
//
// Expected: one valid closed shell, of the loft's offset in three parts and the
// two ends; its edges 2 from the body's faces, none of its faces nearer; and the
// volume of the OCCT lab's run (the loft's parallel has none in closed form).
// 1.6 inside nothing folds, and the loft's offset stays one face.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Geom_Surface.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);

// An ellipse 40 x 10 at the bottom, a circle of radius 10 at a height of 25; the
// seam beside neither fold, a quarter round from the ellipse's end.
TopoDS_Shape loft_body() {
  const gp_Dir up(0, 0, 1);
  const gp_Dir along(1, 0, 0);
  const gp_Elips ellipse(gp_Ax2(gp_Pnt(0, 0, 0), up, along), 20.0, 5.0);
  const gp_Circ circle(gp_Ax2(gp_Pnt(0, 0, 25), up, along), 10.0);
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(ellipse, 0.5 * kPi, 2.5 * kPi).Edge()).Wire());
  loft.AddWire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(circle, 0.5 * kPi, 2.5 * kPi).Edge()).Wire());
  loft.Build();
  return loft.IsDone() ? loft.Shape() : TopoDS_Shape();
}

double distance_to(const TopoDS_Shape& side, const gp_Pnt& point) {
  return BRepExtrema_DistShapeShape(BRepBuilderAPI_MakeVertex(point).Vertex(), side).Value();
}

void check_inside(double depth, int faces, double expected) {
  std::printf("the loft from an ellipse to a circle, %.1f inside\n", depth);
  // (a body of its own: the offset writes into its input)
  const TopoDS_Shape body = loft_body();
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  const TopExp_Explorer sides(body, TopAbs_SHELL);
  CHECK(sides.More());
  if (!sides.More()) {
    return;
  }
  const TopoDS_Shape side = sides.Current();
  TopoDS_Shape result;
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(body, -depth, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape();
    if (maker.IsDone()) {
      result = maker.Shape();
    }
  } catch (const Standard_Failure& failure) {
    std::printf("  the offset raised: %s\n", failure.what());
  }
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  int shells = 0;
  for (TopExp_Explorer it(result, TopAbs_SHELL); it.More(); it.Next()) {
    CHECK(it.Current().Closed());
    builder.Add(solid, it.Current());
    ++shells;
  }
  CHECK(shells == 1);
  CHECK(port::valid(solid));
  std::printf("  %d faces, expected %d\n", port::count_of(solid, TopAbs_FACE), faces);
  CHECK(port::count_of(solid, TopAbs_FACE) == faces);
  GProp_GProps props;
  BRepGProp::VolumeProperties(solid, props, true);
  const double volume = std::abs(props.Mass());
  std::printf("  the volume %.3f, expected %.3f\n", volume, expected);
  CHECK(std::abs(volume - expected) < 1.0e-3 * expected);

  double nearest = 1.0e9;
  double farthest = 0.0;
  for (TopExp_Explorer it(solid, TopAbs_EDGE); it.More(); it.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(it.Current()));
    for (const double part : {0.0, 0.13, 0.5, 0.71}) {
      const double at = curve.FirstParameter() + part * (curve.LastParameter() - curve.FirstParameter());
      const double apart = distance_to(side, curve.Value(at));
      nearest = std::min(nearest, apart);
      farthest = std::max(farthest, apart);
    }
  }
  std::printf("  its edges %.5f to %.5f from the body's faces\n", nearest, farthest);
  CHECK(nearest > depth - 0.001);
  CHECK(farthest < depth + 0.001);

  // A part folded over would lie nearer to the body than the offset is deep.
  constexpr int across = 6;
  double inner = 1.0e9;
  int inside = 0;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    double u1 = 0.0;
    double u2 = 0.0;
    double v1 = 0.0;
    double v2 = 0.0;
    BRepTools::UVBounds(face, u1, u2, v1, v2);
    for (int i = 1; i < across; ++i) {
      for (int k = 1; k < across; ++k) {
        const gp_Pnt2d at(u1 + (u2 - u1) * i / across, v1 + (v2 - v1) * k / across);
        const BRepClass_FaceClassifier where(face, at, 1.0e-7);
        if (where.State() == TopAbs_IN) {
          inner = std::min(inner, distance_to(side, surface->Value(at.X(), at.Y())));
          ++inside;
        }
      }
    }
  }
  std::printf("  %d points of its faces, the nearest %.5f\n", inside, inner);
  CHECK(inside >= 12 * faces);
  CHECK(inner > depth - 0.001);
}

void test_folds_ending_in_a_smooth_stretch() {
  check_inside(2.0, 5, 4382.9);
}

void test_no_fold_no_cut() {
  check_inside(1.6, 3, 5148.0);
}

} // namespace

MITCAD_PORT_TEST("7431", test_folds_ending_in_a_smooth_stretch);
MITCAD_PORT_TEST("7431", test_no_fold_no_cut);
