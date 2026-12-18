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
// - mitcad#4927: a quarter of a cylinder (radius 4, its axis along z
//   through (1, 2)) as a B-spline, its middle pole moved 1e-4 outwards: its
//   cylinder along z (cylinder_along) is that cylinder within the walk's
//   tolerance, and there is none along a tilted direction, nor a surface
//   of revolution about the z axis through the origin.
// - mitcad#4927, a ring: a ring revolved round z from a profile whose outer
//   side is an arc of radius 2 about (10, 0) from the bottom up to 1.5 high,
//   its top flat at 1.5 (the plate's rim and the boss's rounding of the
//   reported designs). The edge between the top and the arc's torus is one
//   circle closed on one vertex; rounded with 0.3 OCCT walks it (a plane and
//   a torus have no analytic blend), and the rounding is the torus about z
//   whose tube, of radius 0.3, has its centre 1.2 up at 10 + sqrt(1.45)
//   (0.3 under the top, 1.7 from the arc's centre). The rounding comes in
//   as one face on that torus, with no B-spline face, the body valid, and
//   its volume OCCT's own walked fillet's within 1e-5.
// - mitcad#4927, a rounding between two cylinders side by side: the lens
//   common to two cylinders of radius 10 about z through (-6, 0) and (6, 0),
//   5 high; its edge at (0, 8) rounded with 1. OCCT walks it (two cylinders
//   have no analytic blend), and the rounding is the cylinder of radius 1
//   along z through (0, sqrt(45)) (at 9 from both axes), about neither
//   cylinder's axis. It comes in as that cylinder, with no B-spline face,
//   the body valid, its volume OCCT's walked fillet's within 1e-5.
// - mitcad#4927, a bevel round a rim: the ring's rim (the circle where its
//   flat top meets the arc's torus) chamfered 0.2. OCCT walks the bevel (a
//   plane and a torus have no analytic chamfer) as one face closed on a
//   seam; the bevel is a cone about z. It comes in as one face on that
//   cone, its edges a line along it (the seam on the cone's own seam line)
//   and circles about z (where the cone crosses the top and the torus),
//   with no B-spline face, the body valid, its volume OCCT's walked
//   chamfer's within 1e-5, and its faces closed: a copy moved 100 mm has
//   the same volume within 1e-6 (edges left up to the fit's tolerance off
//   the cone leave gaps whose share of the volume grows with the distance
//   from the origin; a bevel round a rim 500 mm out moved it by 9e-5).

#include <cmath>
#include <cstdio>
#include <functional>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Builder.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Cone.hxx>
#include <gp_Dir.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Torus.hxx>
#include <gp_Trsf.hxx>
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

// The quarter cylinder of the header, its middle pole moved `push`
// outwards.
TopoDS_Face pushed_cylinder_quarter(double push) {
  const occ::handle<Geom_CylindricalSurface> cylinder =
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(1.0, 2.0, 0.0), gp::DZ(), gp::DX()), 4.0);
  const occ::handle<Geom_RectangularTrimmedSurface> quarter =
      new Geom_RectangularTrimmedSurface(cylinder, 0.0, kPi / 2.0, 0.0, 3.0);
  const occ::handle<Geom_BSplineSurface> spline = GeomConvert::SurfaceToBSplineSurface(quarter);
  const gp_Vec outwards(std::cos(kPi / 4.0), std::sin(kPi / 4.0), 0.0);
  const int i = (spline->NbUPoles() + 1) / 2;
  spline->SetPole(i, 1, spline->Pole(i, 1).Translated(outwards * push));
  BRepBuilderAPI_MakeFace face(spline, 1e-7);
  CHECK(face.IsDone());
  return face.Face();
}

void test_cylinder_along_its_axis() {
  const TopoDS_Face face = pushed_cylinder_quarter(1e-4);
  double deviation = -1.0;
  const occ::handle<Geom_Surface> fitted = detail::cylinder_along(face, gp::DZ(), 1e-4, &deviation);
  CHECK(!fitted.IsNull());
  if (fitted.IsNull()) {
    return;
  }
  std::printf("  cylinder quarter: fitted %s, deviation %.3g\n", fitted->DynamicType()->Name(), deviation);
  CHECK(deviation > 1e-7);
  CHECK(deviation < 1e-4);
  const occ::handle<Geom_CylindricalSurface> cylinder = occ::down_cast<Geom_CylindricalSurface>(fitted);
  CHECK(!cylinder.IsNull());
  if (!cylinder.IsNull()) {
    const gp_Cylinder shape = cylinder->Cylinder();
    std::printf("  cylinder quarter: radius %.7f\n", shape.Radius());
    CHECK(std::abs(shape.Radius() - 4.0) < 1e-4);
    CHECK(shape.Axis().Direction().IsParallel(gp::DZ(), 1e-9));
    CHECK(gp_Lin(shape.Axis()).Distance(gp_Pnt(1.0, 2.0, 0.0)) < 1e-4);
  }
  CHECK(detail::cylinder_along(face, gp_Dir(0.0, 0.1, 1.0), 1e-4).IsNull());
  CHECK(detail::revolution_on_axis(face, gp_Ax1(gp::Origin(), gp::DZ()), 1e-4).IsNull());
}

// Rounds the edges of `shape` that `picked` chooses with `radius` by the
// dressup (the body imported as F1, the rounding F4) and checks its result:
// valid, no B-spline face, its rounding in `faces` faces, each passing
// `expected` (its surface), and its volume OCCT's own walked fillet's of the
// same edges within 1e-5.
void check_rounding(const char* what, const TopoDS_Shape& shape,
                    const std::function<bool(const TopoDS_Edge&)>& picked, double radius, int faces,
                    const std::function<void(const BRepAdaptor_Surface&)>& expected) {
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  const ShapePtr body = import_body(shape, "F1", 0);
  std::vector<std::string> edges;
  for (int i = 0; i < body->edge_count(); ++i) {
    if (picked(body->edge(i))) {
      edges.push_back(body->edge_name(i));
    }
  }
  std::printf("  %s: %d faces, %zu edges rounded\n", what, body->face_count(), edges.size());
  CHECK(!edges.empty());
  if (edges.empty()) {
    return;
  }
  ShapePtr rounded;
  try {
    rounded = fillet("F4", *body, edges, radius);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the rounding failed: %s\n", what, error.what());
    CHECK(false);
    return;
  }
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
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
    std::printf("  %s: rounding face %d: surface type %d\n", what, f, static_cast<int>(type));
    expected(surface);
  }
  std::printf("  %s: %d faces, %d of the rounding, %d B-spline\n", what, rounded->face_count(), rounding_faces,
              splines);
  CHECK(splines == 0);
  CHECK(rounding_faces == faces);
  try {
    BRepFilletAPI_MakeFillet maker(shape);
    for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
      if (picked(TopoDS::Edge(e.Current()))) {
        maker.Add(radius, TopoDS::Edge(e.Current()));
      }
    }
    maker.Build();
    CHECK(maker.IsDone());
    if (maker.IsDone()) {
      int walked_splines = 0;
      for (TopExp_Explorer f(maker.Shape(), TopAbs_FACE); f.More(); f.Next()) {
        walked_splines += BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == GeomAbs_BSplineSurface ? 1 : 0;
      }
      const double walked = volume_of(maker.Shape());
      const double ours = volume_of(rounded->occt());
      std::printf("  %s: volume %.6f, the walked fillet's %.6f (%d B-spline faces)\n", what, ours, walked,
                  walked_splines);
      CHECK(std::abs(ours - walked) <= 1e-5 * walked);
    }
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: OCCT's fillet failed: %s\n", what, failure.what());
    CHECK(false);
  }
}

// The ring of the header: its outer side an arc of radius 2 about (10, 0)
// from the bottom up to `kRingTop`, its top flat there, its inner side a
// cylinder of radius 5, revolved round z.
constexpr double kRingTop = 1.5;

double ring_rim_radius() { return 10.0 + std::sqrt(4.0 - kRingTop * kRingTop); }

TopoDS_Shape revolved_ring() {
  const double half = 0.5 * std::asin(kRingTop / 2.0);
  const gp_Pnt a(5.0, 0.0, 0.0);
  const gp_Pnt b(12.0, 0.0, 0.0);
  const gp_Pnt middle(10.0 + 2.0 * std::cos(half), 0.0, 2.0 * std::sin(half));
  const gp_Pnt c(ring_rim_radius(), 0.0, kRingTop);
  const gp_Pnt d(5.0, 0.0, kRingTop);
  const occ::handle<Geom_TrimmedCurve> arc = GC_MakeArcOfCircle(b, middle, c).Value();
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(a, b).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(arc).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(c, d).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(d, a).Edge());
  CHECK(wire.IsDone());
  if (!wire.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  BRepPrimAPI_MakeRevol revolved(profile, gp_Ax1(gp::Origin(), gp::DZ()));
  return revolved.IsDone() ? revolved.Shape() : TopoDS_Shape();
}

void test_ring_rounding_is_one_torus() {
  const auto rim = [](const TopoDS_Edge& edge) {
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt m = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    return std::abs(std::hypot(m.X(), m.Y()) - ring_rim_radius()) < 1e-6 && std::abs(m.Z() - kRingTop) < 1e-6;
  };
  const double major = 10.0 + std::sqrt(1.7 * 1.7 - 1.2 * 1.2);
  check_rounding("ring", revolved_ring(), rim, 0.3, 1, [&](const BRepAdaptor_Surface& surface) {
    CHECK(surface.GetType() == GeomAbs_Torus);
    if (surface.GetType() != GeomAbs_Torus) {
      return;
    }
    const gp_Torus torus = surface.Torus();
    std::printf("  ring: radii %.7f %.7f (%.7f 0.3), centre %.7f up\n", torus.MajorRadius(), torus.MinorRadius(),
                major, torus.Location().Z());
    CHECK(std::abs(torus.MajorRadius() - major) < 2e-4);
    CHECK(std::abs(torus.MinorRadius() - 0.3) < 2e-4);
    CHECK(std::abs(torus.Location().Z() - 1.2) < 2e-4);
    CHECK(std::hypot(torus.Location().X(), torus.Location().Y()) < 2e-4);
    CHECK(torus.Axis().Direction().IsParallel(gp::DZ(), 1e-6));
  });
}

void test_rounding_between_cylinders_is_a_cylinder() {
  const TopoDS_Shape left =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-6.0, 0.0, 0.0), gp::DZ(), -gp::DX()), 10.0, 5.0).Shape();
  const TopoDS_Shape right =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(6.0, 0.0, 0.0), gp::DZ(), gp::DX()), 10.0, 5.0).Shape();
  const TopoDS_Shape lens = BRepAlgoAPI_Common(left, right).Shape();
  const auto corner = [](const TopoDS_Edge& edge) {
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt m = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    return std::abs(m.X()) < 1e-6 && std::abs(m.Y() - 8.0) < 1e-6;
  };
  const double y = std::sqrt(45.0);
  check_rounding("lens", lens, corner, 1.0, 1, [&](const BRepAdaptor_Surface& surface) {
    CHECK(surface.GetType() == GeomAbs_Cylinder);
    if (surface.GetType() != GeomAbs_Cylinder) {
      return;
    }
    const gp_Cylinder cylinder = surface.Cylinder();
    const double off = gp_Lin(cylinder.Axis()).Distance(gp_Pnt(0.0, y, 0.0));
    std::printf("  lens: radius %.7f, axis %.3g from (0, %.7f)\n", cylinder.Radius(), off, y);
    CHECK(std::abs(cylinder.Radius() - 1.0) < 2e-4);
    CHECK(off < 2e-4);
    CHECK(cylinder.Axis().Direction().IsParallel(gp::DZ(), 1e-6));
  });
}

void test_rim_bevel_is_one_cone() {
  const TopoDS_Shape shape = revolved_ring();
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  const auto rim = [](const TopoDS_Edge& edge) {
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt m = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    return std::abs(std::hypot(m.X(), m.Y()) - ring_rim_radius()) < 1e-6 && std::abs(m.Z() - kRingTop) < 1e-6;
  };
  const ShapePtr body = import_body(shape, "F1", 0);
  std::vector<std::string> edges;
  for (int i = 0; i < body->edge_count(); ++i) {
    if (rim(body->edge(i))) {
      edges.push_back(body->edge_name(i));
    }
  }
  CHECK(edges.size() == 1);
  if (edges.empty()) {
    return;
  }
  constexpr double kDistance = 0.2;
  ChamferSpec spec;
  spec.distance = kDistance;
  ShapePtr bevelled;
  try {
    bevelled = chamfer("F4", *body, edges, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "rim bevel: the chamfer failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(bevelled != nullptr);
  if (!bevelled) {
    return;
  }
  CHECK(BRepCheck_Analyzer(bevelled->occt()).IsValid());
  int bevel_faces = 0;
  int splines = 0;
  for (int f = 0; f < bevelled->face_count(); ++f) {
    const BRepAdaptor_Surface surface(bevelled->face(f));
    const GeomAbs_SurfaceType type = surface.GetType();
    splines += type == GeomAbs_BSplineSurface || type == GeomAbs_BezierSurface ? 1 : 0;
    bool bevel = false;
    for (const std::string& name : bevelled->face_names(f)) {
      bevel = bevel || name.rfind("F4:chamfer(", 0) == 0;
    }
    if (!bevel) {
      continue;
    }
    ++bevel_faces;
    std::printf("  rim bevel: face %d: surface type %d\n", f, static_cast<int>(type));
    CHECK(type == GeomAbs_Cone);
    if (type == GeomAbs_Cone) {
      const gp_Cone cone = surface.Cone();
      std::printf("  rim bevel: semi-angle %.7f, axis %.3g from z\n", cone.SemiAngle(),
                  gp_Lin(cone.Axis()).Distance(gp::Origin()));
      CHECK(cone.Axis().Direction().IsParallel(gp::DZ(), 1e-6));
      CHECK(gp_Lin(cone.Axis()).Distance(gp::Origin()) < 1e-6);
    }
    for (TopExp_Explorer e(bevelled->face(f), TopAbs_EDGE); e.More(); e.Next()) {
      const GeomAbs_CurveType curve = BRepAdaptor_Curve(TopoDS::Edge(e.Current())).GetType();
      std::printf("  rim bevel: an edge of curve type %d\n", static_cast<int>(curve));
      CHECK(curve == GeomAbs_Line || curve == GeomAbs_Circle);
    }
  }
  std::printf("  rim bevel: %d faces, %d of the bevel, %d B-spline\n", bevelled->face_count(), bevel_faces, splines);
  CHECK(splines == 0);
  CHECK(bevel_faces == 1);
  // OCCT's own walked chamfer of the same edge, for the volume.
  const double ours = volume_of(bevelled->occt());
  try {
    BRepFilletAPI_MakeChamfer maker(shape);
    for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
      if (rim(TopoDS::Edge(e.Current()))) {
        maker.Add(kDistance, TopoDS::Edge(e.Current()));
      }
    }
    maker.Build();
    CHECK(maker.IsDone());
    if (maker.IsDone()) {
      const double walked = volume_of(maker.Shape());
      std::printf("  rim bevel: volume %.6f, the walked chamfer's %.6f\n", ours, walked);
      CHECK(std::abs(ours - walked) <= 1e-5 * walked);
    }
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "rim bevel: OCCT's chamfer failed: %s\n", failure.what());
    CHECK(false);
  }
  // The faces close the volume: a copy moved away has the same volume.
  gp_Trsf move;
  move.SetTranslation(gp_Vec(100.0, 0.0, 0.0));
  const TopoDS_Shape moved = BRepBuilderAPI_Transform(bevelled->occt(), move, true).Shape();
  GProp_GProps here;
  GProp_GProps there;
  BRepGProp::VolumeProperties(bevelled->occt(), here, 1e-9);
  BRepGProp::VolumeProperties(moved, there, 1e-9);
  std::printf("  rim bevel: volume %.9f, moved 100 mm %.9f\n", here.Mass(), there.Mass());
  CHECK(std::abs(here.Mass() - there.Mass()) <= 1e-6 * here.Mass());
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_walked_surfaces) {
  test::guarded("test_walked_torus_quarter_is_its_torus", [] { test::test_walked_torus_quarter_is_its_torus(); });
  test::guarded("test_rim_between_cylinder_and_groove_is_one_torus",
                [] { test::test_rim_between_cylinder_and_groove_is_one_torus(); });
  test::guarded("test_cylinder_along_its_axis", [] { test::test_cylinder_along_its_axis(); });
  test::guarded("test_ring_rounding_is_one_torus", [] { test::test_ring_rounding_is_one_torus(); });
  test::guarded("test_rounding_between_cylinders_is_a_cylinder",
                [] { test::test_rounding_between_cylinders_is_a_cylinder(); });
  test::guarded("test_rim_bevel_is_one_cone", [] { test::test_rim_bevel_is_one_cone(); });
  if (test::failures == 0) {
    std::puts("test_fillet_walked_surfaces: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
