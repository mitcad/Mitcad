// SPDX-License-Identifier: MIT
// A bulge in one knot span of a walked face keeps the face off the torus or
// cylinder it otherwise lies on (canonical_walked, mitcad#6818).
//
// How far such a face lies off its surface was measured at 9 and 13 points
// spread evenly along each side, and how far its edges move at 21: a bulge
// between two of them was not seen, and a face farther off than the walk's
// widest tolerance, 0.0001 mm, was put on the surface.
//
// The side here is an arc of radius 2 sqrt(2) in the meridian from (30, 2) to
// (30, 6) (distance from the axis, height), a spline of 40 spans bowed off its
// circle as a walk's approximation is: 1.5e-6 off the circle nearest it. With
// the bulge, 0.0002 mm high in the span from 0.95 to 0.975 of its length,
// recomputed apart from the program: 9, 13 and 21 even points all still see
// 1.5e-6 (0.95 and 1 of the length are points of the 21, nothing between
// them is), the points of every span 2.0e-4.
//
// - A body turned through 1 rad about z with that side: without the bulge
//   the side goes on its torus, with it the side keeps the kernel's surface.
// - The side alone, turned (revolution_on_axis) and drawn out straight
//   (cylinder_along): a torus and a cylinder without the bulge, none with it.

#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <NCollection_HArray1.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec.hxx>

#include "../src/canonical.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kCentre = 28.0; // the arc's centre, from the axis
constexpr double kHeight = 4.0;  // and its height
constexpr double kBow = 5e-6;
constexpr double kBulge = 2e-4;
constexpr double kWidest = 1e-4; // the walk's widest tolerance
constexpr int kSpans = 40;
constexpr int kBulged = 39; // the span with the bulge, from 1
const char* const kSide = "F3:fillet(E{F1:end|F2:side})";

double arc_radius() { return 2.0 * std::sqrt(2.0); }

// How far a point of the arc's plane lies off its circle.
double off_circle(const gp_Pnt& point) {
  return std::hypot(point.X() - kCentre, point.Z() - kHeight) - arc_radius();
}

// The side's arc in the plane y = 0, with a bulge `bulge` high.
occ::handle<Geom_BSplineCurve> side_arc(double bulge) {
  const double radius = arc_radius();
  const occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, kSpans + 1);
  for (int k = 0; k <= kSpans; ++k) {
    const double a = kPi / 2.0 * (static_cast<double>(k) / kSpans - 0.5);
    const double r = radius + kBow * (1.0 + std::cos(4.0 * a));
    points->SetValue(k + 1, gp_Pnt(kCentre + r * std::cos(a), 0.0, kHeight + r * std::sin(a)));
  }
  const auto tangent = [](double a) { return gp_Vec(-std::sin(a), 0.0, std::cos(a)); };
  GeomAPI_Interpolate through(points, false, 1e-9);
  // (Unit tangents as they are: the parameters are chord lengths.)
  through.Load(tangent(-kPi / 4.0), tangent(kPi / 4.0), false);
  through.Perform();
  CHECK(through.IsDone());
  if (!through.IsDone()) {
    return occ::handle<Geom_BSplineCurve>();
  }
  const occ::handle<Geom_BSplineCurve> arc = through.Curve();
  CHECK(arc->NbKnots() == kSpans + 1);
  if (!(bulge > 0.0) || arc->NbKnots() != kSpans + 1) {
    return arc;
  }
  // Of degree 7 the curve's inner knots are fivefold, and two poles bear on
  // one span alone: moved alike they raise its middle by 70/128 of their
  // move, and position, slope and curvature at its ends stay.
  arc->IncreaseDegree(7);
  CHECK(arc->NbPoles() == 5 * kSpans + 3);
  const double from = arc->Knot(kBulged);
  const double to = arc->Knot(kBulged + 1);
  const double middle = 0.5 * (from + to);
  const gp_Pnt before = arc->Value(middle);
  const gp_Vec outwards = gp_Vec(gp_Pnt(kCentre, 0.0, kHeight), before).Normalized();
  for (const int pole : {5 * kBulged - 1, 5 * kBulged}) {
    arc->SetPole(pole, arc->Pole(pole).Translated(outwards * (bulge * 128.0 / 70.0)));
  }
  // The bulge stands in that span and nowhere else.
  CHECK(std::abs(before.Distance(arc->Value(middle)) - bulge) < 1e-9);
  for (int k = 0; k <= 20; ++k) {
    const double t = arc->FirstParameter() + (arc->LastParameter() - arc->FirstParameter()) * k / 20;
    CHECK(std::abs(off_circle(arc->Value(t))) < 3.0 * kBow);
  }
  std::printf("  the bulge from %.4f to %.4f of the side, %.3g off the arc's circle\n", from / arc->LastParameter(),
              to / arc->LastParameter(), off_circle(arc->Value(middle)));
  return arc;
}

// The B-spline face of a swept arc.
TopoDS_Face spline_face(const TopoDS_Shape& swept) {
  const TopoDS_Shape converted = BRepBuilderAPI_NurbsConvert(swept).Shape();
  TopExp_Explorer faces(converted, TopAbs_FACE);
  CHECK(faces.More());
  return faces.More() ? TopoDS::Face(faces.Current()) : TopoDS_Face();
}

// The body of the header, its bowed side a B-spline face named as a rounding.
ShapePtr turned_body(double bulge) {
  const occ::handle<Geom_BSplineCurve> arc = side_arc(bulge);
  if (arc.IsNull()) {
    return nullptr;
  }
  // Up the side, up a cone (whose axis the side is fitted about), down a
  // bore and back along the bottom.
  const gp_Pnt upper(12.0, 0.0, 8.0);
  const gp_Pnt lower(12.0, 0.0, 2.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(arc).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(arc->EndPoint(), upper).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(upper, lower).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(lower, arc->StartPoint()).Edge());
  CHECK(wire.IsDone());
  if (!wire.IsDone()) {
    return nullptr;
  }
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape turned = BRepPrimAPI_MakeRevol(section, gp_Ax1(gp::Origin(), gp::DZ()), 1.0).Shape();
  BRepBuilderAPI_Sewing sewing(1e-6);
  int bowed = 0;
  for (TopExp_Explorer it(turned, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_SurfaceOfRevolution) {
      ++bowed;
      sewing.Add(spline_face(it.Current()));
    } else {
      sewing.Add(it.Current());
    }
  }
  CHECK(bowed == 1);
  sewing.Perform();
  TopExp_Explorer shells(sewing.SewedShape(), TopAbs_SHELL);
  CHECK(shells.More());
  if (!shells.More()) {
    return nullptr;
  }
  BRepBuilderAPI_MakeSolid make(TopoDS::Shell(shells.Current()));
  CHECK(make.IsDone());
  TopoDS_Solid solid = make.Solid();
  BRepLib::OrientClosedSolid(solid);
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  std::vector<Shape::NamedFace> named;
  int others = 0;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    const bool side = BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_BSplineSurface;
    named.push_back({it.Current(), {side ? std::string(kSide) : "R:f" + std::to_string(others++)}});
  }
  return std::make_shared<Shape>(solid, named);
}

// The surface type of the body's side after the walked faces' conversion.
GeomAbs_SurfaceType side_after(double bulge) {
  const ShapePtr body = turned_body(bulge);
  CHECK(body != nullptr);
  if (!body) {
    return GeomAbs_OtherSurface;
  }
  CHECK(body->face_count() == 6);
  CHECK(body->find_faces(kSide).size() == 1);
  BRep_Builder builder;
  TopoDS_Compound empty;
  builder.MakeCompound(empty);
  const Shape none(empty);
  // (None where no face converts: the body stays as it is.)
  const ShapePtr converted = detail::canonical_walked(none, *body);
  const ShapePtr out = converted ? converted : body;
  CHECK(BRepCheck_Analyzer(out->occt()).IsValid());
  const std::vector<int> side = out->find_faces(kSide);
  CHECK(side.size() == 1);
  if (side.size() != 1) {
    return GeomAbs_OtherSurface;
  }
  const BRepAdaptor_Surface surface(out->face(side.front()));
  if (surface.GetType() == GeomAbs_Torus) {
    const gp_Torus torus = surface.Torus();
    std::printf("  the side's torus: radii %.7f %.7f, centre %.7f up\n", torus.MajorRadius(), torus.MinorRadius(),
                torus.Location().Z());
    CHECK(std::abs(torus.MajorRadius() - kCentre) < kWidest);
    CHECK(std::abs(torus.MinorRadius() - arc_radius()) < kWidest);
    CHECK(torus.Location().Distance(gp_Pnt(0.0, 0.0, kHeight)) < kWidest);
  }
  return surface.GetType();
}

void test_side_without_bulge_goes_on_its_torus() { CHECK(side_after(0.0) == GeomAbs_Torus); }

void test_side_with_bulge_keeps_its_surface() { CHECK(side_after(kBulge) == GeomAbs_BSplineSurface); }

void test_fits_see_the_bulge() {
  const gp_Ax1 axis(gp::Origin(), gp::DZ());
  for (const double bulge : {0.0, kBulge}) {
    const occ::handle<Geom_BSplineCurve> arc = side_arc(bulge);
    if (arc.IsNull()) {
      continue;
    }
    const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(arc).Edge();
    const TopoDS_Face turned = spline_face(BRepPrimAPI_MakeRevol(edge, axis, 1.0).Shape());
    const TopoDS_Face drawn = spline_face(BRepPrimAPI_MakePrism(edge, gp_Vec(0.0, 5.0, 0.0)).Shape());
    if (turned.IsNull() || drawn.IsNull()) {
      continue;
    }
    double torus_off = -1.0;
    double cylinder_off = -1.0;
    const occ::handle<Geom_Surface> torus = detail::revolution_on_axis(turned, axis, kWidest, &torus_off);
    const occ::handle<Geom_Surface> cylinder = detail::cylinder_along(drawn, gp::DY(), kWidest, &cylinder_off);
    std::printf("  bulge %g: turned %s (%.3g off), drawn out %s (%.3g off)\n", bulge,
                torus.IsNull() ? "none" : torus->DynamicType()->Name(), torus_off,
                cylinder.IsNull() ? "none" : cylinder->DynamicType()->Name(), cylinder_off);
    if (bulge > 0.0) {
      CHECK(torus.IsNull());
      CHECK(cylinder.IsNull());
      // Within a wider limit both are found, as far off as the bulge is high.
      CHECK(!detail::revolution_on_axis(turned, axis, 1e-3, &torus_off).IsNull());
      CHECK(!detail::cylinder_along(drawn, gp::DY(), 1e-3, &cylinder_off).IsNull());
      std::printf("  bulge %g: %.3g and %.3g off within a wider limit\n", bulge, torus_off, cylinder_off);
      CHECK(std::abs(torus_off - bulge) < 0.05 * bulge);
      CHECK(std::abs(cylinder_off - bulge) < 0.05 * bulge);
    } else {
      CHECK(!occ::down_cast<Geom_ToroidalSurface>(torus).IsNull());
      CHECK(!occ::down_cast<Geom_CylindricalSurface>(cylinder).IsNull());
      CHECK(torus_off < kBow);
      CHECK(cylinder_off < kBow);
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(walked_face_bulge) {
  test::guarded("test_side_without_bulge_goes_on_its_torus", test::test_side_without_bulge_goes_on_its_torus);
  test::guarded("test_side_with_bulge_keeps_its_surface", test::test_side_with_bulge_keeps_its_surface);
  test::guarded("test_fits_see_the_bulge", test::test_fits_see_the_bulge);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
