// SPDX-License-Identifier: MIT
// Port patch 5266: BRepLib::ExtendFace, which the defeaturing
// (BOPAlgo_RemoveFeatures) uses to grow the faces next to a removed feature,
// grows a face on a periodic surface below its start as far as above its
// end where the defeaturing asks for it: where the face's side at the start
// of its range has an edge shared with a removed face (the gap). Stock
// ExtendFace bounded a periodic face's growth below by the surface's first
// bound, so a face starting at exactly 0 (a rounding whose frame's x axis
// points at one of its edges) was not grown below it, and one starting at
// 0.1 only down to 0. Not asked (ExtendFace's default), a face grows as
// stock, so that no face grows past what its gap needs (mitcad#5266,
// follow-up of mitcad#4956).
//
// The bar: 20 x 10 x 5, its end a step of 3 x 2 (x 17 to 20, z 0 to 2) with a
// rounding of 3 from the step's top up to the bar's top, a cylinder sector
// about (17, y, 2) whose parameter runs from 0 at the step (x = 20, z = 2) to
// pi/2 at the top. The step's end face (x = 20, z 0 to 2) removed with a
// reach of 2.5: the rounding, grown below its start, closes the gap down to
// the bottom at x = 17 + sqrt(5); the bar's section is then 17 x 5 and,
// beyond x = 17, the circle above z = 0. Stock the removal was refused.

#include <cmath>

#include <BOPAlgo_Alerts.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Bnd_Box.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The bar with its rounded step at x = 20.
TopoDS_Shape stepped_bar() {
  const TopoDS_Shape bar = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(17, 10, 5)).Shape();
  const TopoDS_Shape step = BRepPrimAPI_MakeBox(gp_Pnt(17, 0, 0), gp_Pnt(20, 10, 2)).Shape();
  // Its axis along -y from y = 10, its x axis at the step: the sector runs
  // from (20, y, 2) at u = 0 to (17, y, 5) at u = pi/2.
  const TopoDS_Shape rounding =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(17, 10, 2), -gp::DY(), gp::DX()), 3.0, 10.0, 0.5 * kPi).Shape();
  const TopoDS_Shape fused = BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(bar, step).Shape(), rounding).Shape();
  ShapeUpgrade_UnifySameDomain unify(fused, true, true, false);
  unify.Build();
  return unify.Shape();
}

// The face of the shape lying in the plane x = level, or a null face.
TopoDS_Face face_at_x(const TopoDS_Shape& shape, double level) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box);
    box.SetGap(0.0);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(x0 - level) < 1e-6 && std::abs(x1 - level) < 1e-6) {
      return TopoDS::Face(f.Current());
    }
  }
  return TopoDS_Face();
}

// The section's area: the bar 17 x 5, and beyond x = 17 the circle of 3
// about (17, 2) above z = 0 (half the disc less half the segment below z = 0).
double section_area() {
  const double segment = 9.0 * std::acos(2.0 / 3.0) - 2.0 * std::sqrt(5.0);
  return 85.0 + 4.5 * kPi - 0.5 * segment;
}

// The step's end face removed with a reach of 2.5: the rounding, which
// starts at its surface's period origin and whose edge at the step borders
// the removed face, is grown below the step to meet the bottom (it reaches
// z = 0 at 0.73 rad below its start; 2.5 is 0.86 rad on its radius of 3).
// Stock it was not grown below its start at all, and the removal was refused.
void test_step_end_removed_at_a_reach_of_2_5() {
  const TopoDS_Shape body = stepped_bar();
  CHECK(port::valid(body));
  CHECK_NEAR_TOL(port::volume_of(body), 10.0 * (85.0 + 6.0 + 2.25 * kPi), 1e-6);
  // The rounding's face starts at its surface's period origin (the case).
  bool starts_at_origin = false;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Cylinder) {
      starts_at_origin = std::abs(surface.FirstUParameter()) < 1e-12;
    }
  }
  CHECK(starts_at_origin);
  const TopoDS_Face end = face_at_x(body, 20.0);
  CHECK(!end.IsNull());
  if (end.IsNull()) {
    return;
  }
  BRepAlgoAPI_Defeaturing maker;
  maker.SetShape(body);
  maker.AddFaceToRemove(end);
  maker.SetRunParallel(false);
  maker.SetToFillHistory(true);
  maker.SetMaximumFaceExtension(2.5);
  maker.Build();
  CHECK(maker.IsDone());
  CHECK(!maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature)));
  if (!maker.IsDone() || maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature))) {
    return;
  }
  const TopoDS_Shape shape = maker.Shape();
  CHECK(port::valid(shape));
  CHECK(maker.IsDeleted(end));
  CHECK_NEAR_TOL(port::volume_of(shape), 10.0 * section_area(), 1e-4);
  // The bottom, the top, the end x = 0, the sides y = 0 and y = 10 and the
  // rounding.
  CHECK(port::count_of(shape, TopAbs_FACE) == 6);
  CHECK(face_at_x(shape, 20.0).IsNull());
}

// The angle by which ExtendFace grows a face on a cylinder of radius 5 for a
// length of 2.5 (GeomAdaptor_Surface::UResolution: 2 asin(2.5 / 10), the
// angle of a chord of 2.5), about 0.5054 rad.
double grown_angle() {
  return 2.0 * std::asin(0.25);
}

// A face on a cylinder of radius 5 from u = `from` to pi / 2 + `from`, v 0 to
// 8, grown by 2.5 on every side, asked to grow below its start past the
// surface's first bound (as the defeaturing asks where that side borders the
// removed faces): about 0.5 rad below and above its range, 2.5 below and
// above in v, whatever its start. Stock a face starting at 0 was not grown
// below it, one starting at 0.1 only down to 0.
void check_grown_by_its_reach_below_its_start(double from) {
  const occ::handle<Geom_CylindricalSurface> cylinder =
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp::DZ(), gp::DX()), 5.0);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(cylinder, from, from + 0.5 * kPi, 0.0, 8.0, 1e-7).Face();
  TopoDS_Face extended;
  BRepLib::ExtendFace(face, 2.5, true, true, true, true, extended, true, true);
  CHECK(!extended.IsNull());
  if (extended.IsNull()) {
    return;
  }
  CHECK(port::valid(extended));
  CHECK_NEAR_TOL(port::area_of(extended), 5.0 * (0.5 * kPi + 2.0 * grown_angle()) * 13.0, 1e-6);
  // It covers the points 0.45 rad below its start and above its end.
  for (const double angle : {from - 0.45, from + 0.5 * kPi + 0.45}) {
    const gp_Pnt point(5.0 * std::cos(angle), 5.0 * std::sin(angle), 4.0);
    BRepClass_FaceClassifier inside(extended, point, 1e-6);
    CHECK(inside.State() == TopAbs_IN);
  }
  // Not past them.
  for (const double angle : {from - 0.55, from + 0.5 * kPi + 0.55}) {
    const gp_Pnt point(5.0 * std::cos(angle), 5.0 * std::sin(angle), 4.0);
    BRepClass_FaceClassifier inside(extended, point, 1e-6);
    CHECK(inside.State() == TopAbs_OUT);
  }
}

// A face starting at exactly the period's origin.
void test_face_from_the_origin_grown_below_it() {
  check_grown_by_its_reach_below_its_start(0.0);
}

// A face starting 0.1 above it: grown 0.5 below, not only to the origin.
void test_face_just_above_the_origin_grown_past_it() {
  check_grown_by_its_reach_below_its_start(0.1);
}

// A face away from the origin, as stock.
void test_face_off_the_origin_grown_as_before() {
  check_grown_by_its_reach_below_its_start(2.0);
}

// Not asked to (the side borders no removed face, the default), a face
// starting at the origin keeps the stock growth: none below its start, so
// that the defeaturing grows no face past what its gap needs.
void test_face_from_the_origin_not_asked_grown_as_stock() {
  const occ::handle<Geom_CylindricalSurface> cylinder =
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp::DZ(), gp::DX()), 5.0);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(cylinder, 0.0, 0.5 * kPi, 0.0, 8.0, 1e-7).Face();
  TopoDS_Face extended;
  BRepLib::ExtendFace(face, 2.5, true, true, true, true, extended);
  CHECK(!extended.IsNull());
  if (extended.IsNull()) {
    return;
  }
  CHECK(port::valid(extended));
  CHECK_NEAR_TOL(port::area_of(extended), 5.0 * (0.5 * kPi + grown_angle()) * 13.0, 1e-6);
  for (const double angle : {-0.45, 0.5 * kPi + 0.45}) {
    const gp_Pnt point(5.0 * std::cos(angle), 5.0 * std::sin(angle), 4.0);
    BRepClass_FaceClassifier inside(extended, point, 1e-6);
    CHECK(inside.State() == (angle < 0.0 ? TopAbs_OUT : TopAbs_IN));
  }
}

// A face on a torus of radii 20 and 5 (u 1 to 2, v from 0 to pi / 2, its
// tube's range starting at its period origin) grown by 2.5 and asked to grow
// below its start: about 0.5 rad below its start in v too, not past it.
void test_torus_face_from_its_tube_origin_grown_below_it() {
  const occ::handle<Geom_ToroidalSurface> torus =
      new Geom_ToroidalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp::DZ(), gp::DX()), 20.0, 5.0);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(torus, 1.0, 2.0, 0.0, 0.5 * kPi, 1e-7).Face();
  TopoDS_Face extended;
  BRepLib::ExtendFace(face, 2.5, true, true, true, true, extended, true, true);
  CHECK(!extended.IsNull());
  if (extended.IsNull()) {
    return;
  }
  CHECK(port::valid(extended));
  for (const double v : {-0.45, -0.55, 0.5 * kPi + 0.45, 0.5 * kPi + 0.55}) {
    const gp_Pnt point = torus->Value(1.5, v);
    BRepClass_FaceClassifier inside(extended, point, 1e-6);
    const bool within = std::abs(v + 0.45) < 1e-9 || std::abs(v - 0.5 * kPi - 0.45) < 1e-9;
    CHECK(inside.State() == (within ? TopAbs_IN : TopAbs_OUT));
  }
}

} // namespace

MITCAD_PORT_TEST("5266", test_step_end_removed_at_a_reach_of_2_5);
MITCAD_PORT_TEST("5266", test_face_from_the_origin_grown_below_it);
MITCAD_PORT_TEST("5266", test_face_just_above_the_origin_grown_past_it);
MITCAD_PORT_TEST("5266", test_face_off_the_origin_grown_as_before);
MITCAD_PORT_TEST("5266", test_face_from_the_origin_not_asked_grown_as_stock);
MITCAD_PORT_TEST("5266", test_torus_face_from_its_tube_origin_grown_below_it);
