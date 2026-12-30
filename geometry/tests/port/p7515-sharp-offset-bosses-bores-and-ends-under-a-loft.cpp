// SPDX-License-Identifier: MIT
// Port patch 7515 (mitcad#7515, follow-up of mitcad#7431): the sharp offset of
// a loft in one surface with a boss or a bore in it, and of a plate under such a
// loft at depths and with seams at which it did not end or was refused.
//
// What goes wrong is told cause by cause in opencascade-patch-tests.md, section
// 7515. In short, without the patch:
// - the plate 2.1 inside, and two bodies with the loft's seam elsewhere, 2
//   inside, never end: the value of an offset surface is asked for far off it;
// - a boss is missing in the offset, which comes back as done and valid;
// - a bore through the loft is refused, a blind one refused or missing too;
// - the plate 1.9 and 2.2 inside is refused: a piece of the section is left out,
//   its end taken to be off the offset, and a loop is too narrow for the curve
//   fitted to the section.
//
// Expected: one valid closed shell of every face the body has (and one more for
// each fold cut away), no point of its edges nearer to the body than the offset
// is deep, and the volume of the OCCT lab's run (a loft's parallel has none in
// closed form). A boss and a bore on the one side of the loft and on the other
// are mirror images: their volumes are one.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgo.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <GeomAbs_Shape.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_OffsetSurface.hxx>
#include <NCollection_Array2.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);

// The solid of a boolean's result; null where it failed.
template <class Operation>
TopoDS_Shape solid_of(Operation&& operation) {
  const bool is_done = operation.IsDone() && !operation.HasErrors();
  CHECK(is_done);
  const TopExp_Explorer solids(is_done ? operation.Shape() : TopoDS_Shape(), TopAbs_SOLID);
  return is_done && solids.More() ? solids.Current() : TopoDS_Shape();
}

// The loft from an ellipse, `along` by `across` in half, up to a circle of 10 at
// a height of 25; its seam lies on the +Y side.
TopoDS_Shape ellipse_loft(double along, double across) {
  const gp_Dir up(0, 0, 1);
  const gp_Dir x(1, 0, 0);
  const gp_Elips ellipse(gp_Ax2(gp_Pnt(0, 0, 0), up, x), along, across);
  const gp_Circ circle(gp_Ax2(gp_Pnt(0, 0, 25), up, x), 10.0);
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(ellipse, 0.5 * kPi, 2.5 * kPi).Edge()).Wire());
  loft.AddWire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(circle, 0.5 * kPi, 2.5 * kPi).Edge()).Wire());
  loft.Build();
  CHECK(loft.IsDone());
  return loft.IsDone() ? loft.Shape() : TopoDS_Shape();
}

// A cylinder that runs along Y, from this Y on, to the +Y side or to the -Y one.
TopoDS_Shape cylinder(double y, double z, bool is_to_plus, double radius, double length) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, y, z), gp_Dir(0, is_to_plus ? 1 : -1, 0)), radius, length).Shape();
}

// A plate 56 x 24 x 3, its corners rounded by 3, under a ruled loft up to a
// circle of 10 tilted by 20 degrees at a height of 25: one solid of 11 faces. The
// loft is one surface, its seam from the outline's point `start` on (0 to 7).
TopoDS_Shape plate_with_loft(int start) {
  const double half_length = 28.0;
  const double half_width = 12.0;
  const double corner = 3.0;
  const double thickness = 3.0;
  const double x = half_length - corner;
  const double y = half_width - corner;
  const auto point = [&](int i, double z) {
    const gp_Pnt points[8] = {{x, -half_width, z}, {half_length, -y, z}, {half_length, y, z},   {x, half_width, z},
                              {-x, half_width, z}, {-half_length, y, z}, {-half_length, -y, z}, {-x, -half_width, z}};
    return points[i % 8];
  };
  const auto outline = [&](double z) {
    BRepBuilderAPI_MakeWire wire;
    for (int i = 0; i < 8; ++i) {
      const int at = (i + start) % 8;
      if (at % 2 == 1) {
        wire.Add(BRepBuilderAPI_MakeEdge(point(at, z), point(at + 1, z)).Edge());
      } else {
        // from -90, 0, 90 and 180 degrees
        const double from = 0.5 * kPi * (at / 2 - 1);
        const gp_Pnt centre(at == 0 || at == 2 ? x : -x, at == 2 || at == 4 ? y : -y, z);
        const gp_Circ circle(gp_Ax2(centre, gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), corner);
        wire.Add(BRepBuilderAPI_MakeEdge(circle, from, from + 0.5 * kPi).Edge());
      }
    }
    return wire.IsDone() ? wire.Wire() : TopoDS_Wire();
  };
  const TopoDS_Wire bottom = outline(0.0);
  const TopoDS_Wire top = outline(thickness);
  CHECK(!bottom.IsNull() && !top.IsNull());
  if (bottom.IsNull() || top.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape plate =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(bottom, true).Face(), gp_Vec(0, 0, thickness)).Shape();
  // the circle starts over the outline's first point
  const gp_Pnt first = point(start, 0.0);
  const double tilt = 20.0 * kPi / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, 25), gp_Dir(-std::sin(tilt), 0, std::cos(tilt)),
                    gp_Dir(first.X() * std::cos(tilt), first.Y(), first.X() * std::sin(tilt)));
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(BRepAlgo::ConcatenateWire(top, GeomAbs_C1));
  loft.AddWire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(gp_Circ(axes, 10.0)).Edge()).Wire());
  loft.Build();
  CHECK(loft.IsDone());
  return loft.IsDone() ? solid_of(BRepAlgoAPI_Fuse(plate, loft.Shape())) : TopoDS_Shape();
}

// What the offset has to come to: `volume` 0, where it may be not done too;
// `edges` 0, where they are not counted.
struct Expected {
  int faces;
  double volume;
  int edges = 0;
};

// The body's sharp offset by this distance, inside where negative, as MitCad's
// Shell asks for it. (Each body is one of its own: the offset writes into its
// input.) Returns the volume, 0 where there is none.
double check_offset(const char* what, const TopoDS_Shape& body, double distance, const Expected& expected) {
  std::printf("%s, by %.1f\n", what, distance);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return 0.0;
  }
  CHECK(port::valid(body));
  const TopExp_Explorer sides(body, TopAbs_SHELL);
  CHECK(sides.More());
  if (!sides.More()) {
    return 0.0;
  }
  const TopoDS_Shape side = sides.Current();
  TopoDS_Shape result;
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(body, distance, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape();
    if (maker.IsDone()) {
      result = maker.Shape();
    }
  } catch (const Standard_Failure& failure) {
    std::printf("  the offset raised: %s\n", failure.what());
  }
  if (result.IsNull()) {
    std::printf("  not done\n");
    CHECK(expected.volume == 0.0);
    return 0.0;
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
  std::printf("  %d faces, expected %d\n", port::count_of(solid, TopAbs_FACE), expected.faces);
  CHECK(expected.volume == 0.0 ? port::count_of(solid, TopAbs_FACE) >= expected.faces
                               : port::count_of(solid, TopAbs_FACE) == expected.faces);
  std::printf("  %d edges, expected %d\n", port::count_of(solid, TopAbs_EDGE), expected.edges);
  CHECK(expected.edges == 0 || port::count_of(solid, TopAbs_EDGE) == expected.edges);
  GProp_GProps props;
  BRepGProp::VolumeProperties(solid, props, true);
  const double volume = std::abs(props.Mass());
  std::printf("  the volume %.3f, expected %.3f\n", volume, expected.volume);
  CHECK(expected.volume == 0.0 || std::abs(volume - expected.volume) < 2.0e-3 * expected.volume);
  double nearest = 1.0e9;
  for (TopExp_Explorer it(solid, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    for (const double part : {0.0, 0.13, 0.5, 0.71}) {
      const double at = curve.FirstParameter() + part * (curve.LastParameter() - curve.FirstParameter());
      const BRepExtrema_DistShapeShape apart(BRepBuilderAPI_MakeVertex(curve.Value(at)).Vertex(), side);
      nearest = std::min(nearest, apart.Value());
    }
  }
  std::printf("  its edges at least %.5f from the body's faces\n", nearest);
  CHECK(nearest > std::abs(distance) - 0.01);
  return volume;
}

// The first two of the ticket: these never ended.
void test_offsets_that_did_not_end() {
  check_offset("the plate under its loft", plate_with_loft(3), -2.1, {11, 0.0});
  check_offset("the same, the loft's seam at the outline's point 6", plate_with_loft(6), -2.0, {13, 12273.0});
  check_offset("the same, the loft's seam at the outline's point 2", plate_with_loft(2), -2.0, {11, 0.0});
}

// The third: a boss of radius 4 on the side away from the loft's seam was left
// out. Over the seam it was right. Outside the boss is there too. Away from the
// seam the rim has two edges in the offset as in the body: the section round the
// boss is not cut once more for the body's corner.
void test_boss_in_the_middle_of_a_closed_face() {
  const auto with_boss = [](bool is_over_seam) {
    return solid_of(BRepAlgoAPI_Fuse(ellipse_loft(20, 8), cylinder(0, 12, is_over_seam, 4, 14)));
  };
  const double away = check_offset("a loft with a boss away from its seam", with_boss(false), -2.0, {5, 5894.7, 7});
  const double over = check_offset("a loft with a boss over its seam", with_boss(true), -2.0, {5, 5894.7});
  CHECK(std::abs(away - over) < 1.0e-3 * over);
  check_offset("a loft with a boss away from its seam", with_boss(false), 1.0, {5, 13893.0, 7});
}

// The fourth: a bore through both sides, over the seam and away from it, was
// refused. A blind one was right in the one loft, by the way its section was cut,
// and left out of a valid solid in the other.
void test_bore_in_a_closed_face() {
  check_offset("a loft with a bore through it",
               solid_of(BRepAlgoAPI_Cut(ellipse_loft(20, 8), cylinder(-20, 12, true, 1.5, 40))), -2.0, {4, 5302.8});
  check_offset("a loft with a blind bore",
               solid_of(BRepAlgoAPI_Cut(ellipse_loft(20, 8), cylinder(-20, 12, true, 1.5, 17))), -1.6, {5, 6443.5, 7});
  check_offset("a narrower loft with a blind bore",
               solid_of(BRepAlgoAPI_Cut(ellipse_loft(20, 5), cylinder(-20, 12, true, 1.5, 17))), -1.6, {5, 5004.6, 7});
}

// A bore through the plate's loft where it folds over itself: the faces parted at
// the folds keep the holes.
void test_folds_in_a_face_with_holes() {
  check_offset("the plate under its loft, bored through",
               solid_of(BRepAlgoAPI_Cut(plate_with_loft(3), cylinder(-40, 12, true, 1.5, 80))), -2.0, {14, 11697.0});
}

// 2.2 inside, one of the folds has just begun: its loop is 0.001 long, less than
// what the curve fitted to the section leaves it by. 1.9 inside, the section
// turns back between two of its pieces, and an end of one was taken to be off the
// offset it lies on.
void test_folds_that_have_just_begun() {
  check_offset("the plate under its loft", plate_with_loft(3), -1.9, {13, 12808.0});
  check_offset("the plate under its loft", plate_with_loft(3), -2.2, {14, 11850.0});
}

// The value of an offset surface whose basis has no normal anywhere: a patch
// whose points all lie on a line. The point is shifted towards the middle of the
// patch until there is a normal or the middle is passed. From a parameter of
// 1.7e7 on the first step, 1e-9 long, is lost in rounding, and this did not end;
// nor for a point that is no number. On either side of that limit it is told
// that there is no value.
void test_offset_surface_far_off_its_patch() {
  std::printf("the value of an offset surface without a normal\n");
  NCollection_Array2<gp_Pnt> poles(1, 2, 1, 2);
  poles.SetValue(1, 1, gp_Pnt(0, 0, 0));
  poles.SetValue(1, 2, gp_Pnt(1, 0, 0));
  poles.SetValue(2, 1, gp_Pnt(1, 0, 0));
  poles.SetValue(2, 2, gp_Pnt(2, 0, 0));
  const occ::handle<Geom_OffsetSurface> surface(new Geom_OffsetSurface(new Geom_BezierSurface(poles), 2.0));
  for (const double at : {0.3, 1.0e6, 1.6e7, 1.8e7, 1.0e9, std::numeric_limits<double>::quiet_NaN()}) {
    bool has_value = true;
    try {
      const gp_Pnt point = surface->Value(at, at);
      has_value = std::isfinite(point.X());
    } catch (const Standard_Failure&) {
      has_value = false;
    }
    std::printf("  at %g: %s\n", at, has_value ? "a value" : "none");
    CHECK(!has_value);
  }
}

} // namespace

MITCAD_PORT_TEST("7515", test_offsets_that_did_not_end);
MITCAD_PORT_TEST("7515", test_boss_in_the_middle_of_a_closed_face);
MITCAD_PORT_TEST("7515", test_bore_in_a_closed_face);
MITCAD_PORT_TEST("7515", test_folds_in_a_face_with_holes);
MITCAD_PORT_TEST("7515", test_folds_that_have_just_begun);
MITCAD_PORT_TEST("7515", test_offset_surface_far_off_its_patch);
