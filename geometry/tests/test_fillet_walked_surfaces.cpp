// SPDX-License-Identifier: MIT
// The faces a fillet walked, taken as the analytic surfaces they lie on
// within the walk's tolerance (canonical_walked, canonical.hpp,
// mitcad#4834). Where OCCT has no analytic construction for a blend it
// walks it and stores its approximation, a B-spline surface within its 3D
// approximation tolerance (1e-4 at its defaults); the dressup took B-spline
// faces as analytic only within 1e-7, so a rounding along a circle stayed a
// spline where the bodies the files store have a torus.
//
// - A quarter of a torus (major radius 9, minor 1) as a rational B-spline,
//   its middle pole moved 3e-4 along the surface's normal (the surface then
//   lies about 5e-5 off the torus at its middle, as a walk's approximation
//   lies off its blend): canonical_dressup (1e-7) leaves it as a new face,
//   and its fit about the torus's axis (revolution_on_axis, the axis a
//   face beside a rounding gives it) is that torus, the fit's deviation the
//   surface's (between 1e-6 and 1e-4); about an axis 1 mm off there is none.
// - The reported design's rounding: a cylinder of radius 10, 6 high, its
//   seam at +y, with a groove cut round its top by a torus about its axis
//   (major radius 10, minor 5, its centre 8 up, its seam at +x); the edge
//   where the cylinder meets the groove (a circle of radius 10, 3 up, in
//   two pieces between the seams) rounded with 1. OCCT walks the rounding
//   (a cylinder and a torus have no analytic blend) in two pieces; the
//   ball's centre runs round the circle of radius 9 at 8 - sqrt(35) up
//   (at 1 from the cylinder, at 6 from the groove's circle of centres), so
//   the rounding is the torus of radius 1 about that circle, one face, as
//   the file stores it. The fillet's result has no B-spline face, its
//   rounding is one face on that torus, the body is valid, and its volume
//   is OCCT's own walked fillet's within 1e-5.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Builder.hxx>
#include <GProp_GProps.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec.hxx>

#include "../src/canonical.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

TopoDS_Compound empty_compound() {
  BRep_Builder builder;
  TopoDS_Compound none;
  builder.MakeCompound(none);
  return none;
}

// The torus quarter, its middle pole moved `push` along the normal.
TopoDS_Face pushed_torus_quarter(double push) {
  const occ::handle<Geom_ToroidalSurface> torus = new Geom_ToroidalSurface(gp_Ax3(gp::Origin(), gp::DZ()), 9.0, 1.0);
  const occ::handle<Geom_RectangularTrimmedSurface> quarter =
      new Geom_RectangularTrimmedSurface(torus, 0.0, kPi / 2.0, 0.0, kPi / 2.0);
  const occ::handle<Geom_BSplineSurface> spline = GeomConvert::SurfaceToBSplineSurface(quarter);
  gp_Pnt point;
  gp_Vec du;
  gp_Vec dv;
  torus->D1(kPi / 4.0, kPi / 4.0, point, du, dv);
  const gp_Vec normal = du.Crossed(dv).Normalized();
  const int i = (spline->NbUPoles() + 1) / 2;
  const int j = (spline->NbVPoles() + 1) / 2;
  spline->SetPole(i, j, spline->Pole(i, j).Translated(normal * push));
  BRepBuilderAPI_MakeFace face(spline, 1e-7);
  CHECK(face.IsDone());
  return face.Face();
}

void test_walked_torus_quarter_is_its_torus() {
  const TopoDS_Face face = pushed_torus_quarter(3e-4);
  // How far the moved surface lies off the torus at its middle.
  {
    const BRepAdaptor_Surface surface(face);
    const gp_Pnt middle = surface.Value(0.5 * (surface.FirstUParameter() + surface.LastUParameter()),
                                        0.5 * (surface.FirstVParameter() + surface.LastVParameter()));
    const double off = std::abs(std::hypot(std::hypot(middle.X(), middle.Y()) - 9.0, middle.Z()) - 1.0);
    std::printf("  torus quarter: %.3g off the torus at its middle\n", off);
    CHECK(off > 1e-5);
    CHECK(off < 1e-4);
  }
  const Shape none(empty_compound());
  const Shape given(face);
  CHECK(detail::canonical_dressup(none, given) == nullptr);
  double deviation = -1.0;
  const occ::handle<Geom_Surface> fitted =
      detail::revolution_on_axis(face, gp_Ax1(gp::Origin(), gp::DZ()), 1e-4, &deviation);
  CHECK(!fitted.IsNull());
  if (fitted.IsNull()) {
    return;
  }
  std::printf("  torus quarter: fitted %s, deviation %.3g\n", fitted->DynamicType()->Name(), deviation);
  CHECK(deviation > 1e-6);
  CHECK(deviation < 1e-4);
  const occ::handle<Geom_ToroidalSurface> torus = occ::down_cast<Geom_ToroidalSurface>(fitted);
  CHECK(!torus.IsNull());
  if (!torus.IsNull()) {
    std::printf("  torus quarter: radii %.7f %.7f, centre %.3g %.3g %.3g\n", torus->MajorRadius(),
                torus->MinorRadius(), torus->Location().X(), torus->Location().Y(), torus->Location().Z());
    CHECK(std::abs(torus->MajorRadius() - 9.0) < 1e-4);
    CHECK(std::abs(torus->MinorRadius() - 1.0) < 1e-4);
    CHECK(torus->Location().Distance(gp::Origin()) < 1e-4);
    CHECK(torus->Axis().Direction().IsParallel(gp::DZ(), 1e-9));
  }
  CHECK(detail::revolution_on_axis(face, gp_Ax1(gp_Pnt(1.0, 0.0, 0.0), gp::DZ()), 1e-4).IsNull());
}

// The cylinder with the groove round its top (see the header).
TopoDS_Shape grooved_cylinder() {
  const TopoDS_Shape cylinder =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp::Origin(), gp::DZ(), gp::DY()), 10.0, 6.0).Shape();
  const TopoDS_Shape groove = BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0.0, 0.0, 8.0), gp::DZ(), gp::DX()), 10.0, 5.0).Shape();
  return BRepAlgoAPI_Cut(cylinder, groove).Shape();
}

// Whether an edge's middle lies on the circle of radius 10, 3 up.
bool on_rim(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  const gp_Pnt m = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
  return std::abs(std::hypot(m.X(), m.Y()) - 10.0) < 1e-6 && std::abs(m.Z() - 3.0) < 1e-6;
}

void test_rim_between_cylinder_and_groove_is_one_torus() {
  const TopoDS_Shape shape = grooved_cylinder();
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  const ShapePtr body = import_body(shape, "F1", 0);
  std::vector<std::string> rim;
  for (int i = 0; i < body->edge_count(); ++i) {
    if (on_rim(body->edge(i))) {
      rim.push_back(body->edge_name(i));
    }
  }
  std::printf("  grooved cylinder: %d faces, the rim in %zu pieces\n", body->face_count(), rim.size());
  CHECK(!rim.empty());
  if (rim.empty()) {
    return;
  }
  ShapePtr rounded;
  try {
    rounded = fillet("F4", *body, rim, 1.0);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the rounding failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  const double centre = 8.0 - std::sqrt(35.0);
  int rounding_faces = 0;
  int splines = 0;
  for (int f = 0; f < rounded->face_count(); ++f) {
    const BRepAdaptor_Surface surface(rounded->face(f));
    const GeomAbs_SurfaceType type = surface.GetType();
    splines += type == GeomAbs_BSplineSurface || type == GeomAbs_BezierSurface ? 1 : 0;
    bool rounding = false;
    for (const std::string& name : rounded->face_names(f)) {
      rounding = rounding || name.rfind("F4:fillet(", 0) == 0;
    }
    if (!rounding) {
      continue;
    }
    ++rounding_faces;
    std::printf("  rounding face %d: surface type %d\n", f, static_cast<int>(type));
    if (type == GeomAbs_BSplineSurface) {
      // Why it stayed a spline: the fit about the axis, for the log.
      double deviation = -1.0;
      const occ::handle<Geom_Surface> fitted = detail::revolution_on_axis(
          rounded->face(f), gp_Ax1(gp::Origin(), gp::DZ()), 1e-4, &deviation);
      std::printf("  rounding face %d: fit about the axis %s, deviation %.3g\n", f,
                  fitted.IsNull() ? "none" : fitted->DynamicType()->Name(), deviation);
    }
    CHECK(type == GeomAbs_Torus);
    if (type == GeomAbs_Torus) {
      const gp_Torus torus = surface.Torus();
      std::printf("  rounding face %d: radii %.7f %.7f, centre %.7f up\n", f, torus.MajorRadius(),
                  torus.MinorRadius(), torus.Location().Z());
      CHECK(std::abs(torus.MajorRadius() - 9.0) < 2e-4);
      CHECK(std::abs(torus.MinorRadius() - 1.0) < 2e-4);
      CHECK(std::abs(torus.Location().Z() - centre) < 2e-4);
      CHECK(std::hypot(torus.Location().X(), torus.Location().Y()) < 2e-4);
      CHECK(torus.Axis().Direction().IsParallel(gp::DZ(), 1e-6));
    }
  }
  std::printf("  rounded: %d faces, %d of the rounding, %d B-spline\n", rounded->face_count(), rounding_faces,
              splines);
  CHECK(splines == 0);
  CHECK(rounding_faces == 1);
  CHECK(rounded->face_count() == body->face_count() + 1);
  // OCCT's own walked fillet of the same edges, for the volume.
  try {
    BRepFilletAPI_MakeFillet maker(shape);
    for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
      if (on_rim(TopoDS::Edge(e.Current()))) {
        maker.Add(1.0, TopoDS::Edge(e.Current()));
      }
    }
    maker.Build();
    CHECK(maker.IsDone());
    if (maker.IsDone()) {
      const double walked = volume_of(maker.Shape());
      const double ours = volume_of(rounded->occt());
      std::printf("  volume %.6f, the walked fillet's %.6f\n", ours, walked);
      CHECK(std::abs(ours - walked) <= 1e-5 * walked);
    }
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "OCCT's fillet failed: %s\n", failure.what());
    CHECK(false);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_walked_surfaces) {
  test::guarded("test_walked_torus_quarter_is_its_torus", [] { test::test_walked_torus_quarter_is_its_torus(); });
  test::guarded("test_rim_between_cylinder_and_groove_is_one_torus",
                [] { test::test_rim_between_cylinder_and_groove_is_one_torus(); });
  if (test::failures == 0) {
    std::puts("test_fillet_walked_surfaces: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
