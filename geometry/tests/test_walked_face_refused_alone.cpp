// SPDX-License-Identifier: MIT
// A walked face the converted body is refused for is left as the kernel made
// it, and the walked faces elsewhere on the body still go on their surfaces
// (canonical_walked, mitcad#6647, GitHub #1886).
//
// In the reported design one ring's rounding, refused because its boundary
// would move 0.00004 mm where its fit explains 0.00002, kept every walked face
// of the body from its surface, the pieces of another torus 90 mm away among
// them: a refusal that named no face ended the conversion.
//
// Here a body turned through 1 rad about z. Two of its sides are arcs of
// radius 2 sqrt(2) in the meridian, bowed off the circle nearest them by a few
// 1e-6 as a walk's approximation is, given as B-spline faces:
// - the outer side, from (30, 2) to (30, 6) (distance from the axis, height),
//   1.5e-6 off that circle, meets its neighbours at 45 and 38 degrees: its
//   corners move by 2.4e-6 at most, and it goes on its torus;
// - the inner side, from (10, 6) to (10, 2), 8.0e-6 off that circle (taken
//   within the walk's 1e-5), goes on at its upper end into a cone only 6
//   degrees off it. Its torus crosses that cone 8.0e-6 / sin(6 degrees) =
//   7.6e-5 from the side's end, more than the 3e-5 its fit explains for a
//   corner: with it on its torus the body is refused, and it stays as it is.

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
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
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

constexpr double kTurn = 1.0;
// The bows' sizes. The circle nearest a bowed arc (least squares over 13
// points spread evenly, as the fit takes them) lies 0.298 of the bow off it.
constexpr double kOuterBow = 5e-6;
constexpr double kInnerBow = 2.7e-5;
const char* const kOuter = "F3:fillet(E{F1:end|F2:side})";
const char* const kInner = "F4:fillet(E{F1:start|F2:side})";

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// A quarter of the circle of radius 2 sqrt(2) about (x, z), its middle at the
// angle `middle`, bowed outwards off it by bow (1 + cos(4 a)), a the angle
// from its middle: its ends and its tangents there are the circle's.
occ::handle<Geom_BSplineCurve> bowed_quarter(double x, double z, double middle, double bow) {
  constexpr int kPoints = 41;
  const double radius = 2.0 * std::sqrt(2.0);
  const occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, kPoints);
  for (int k = 0; k < kPoints; ++k) {
    const double a = kPi / 2.0 * (static_cast<double>(k) / (kPoints - 1) - 0.5);
    const double r = radius + bow * (1.0 + std::cos(4.0 * a));
    points->SetValue(k + 1, gp_Pnt(x + r * std::cos(middle + a), 0.0, z + r * std::sin(middle + a)));
  }
  const auto tangent = [&](double a) { return gp_Vec(-std::sin(middle + a), 0.0, std::cos(middle + a)); };
  GeomAPI_Interpolate through(points, false, 1e-9);
  // (Unit tangents as they are: the parameters are chord lengths. Asked to
  // scale them, OCCT measures the last one on a parabola through the first
  // three points; it came out 1.57 times too long, and the arc's last piece
  // swung 1.9e-4 off its circle.)
  through.Load(tangent(-kPi / 4.0), tangent(kPi / 4.0), false);
  through.Perform();
  CHECK(through.IsDone());
  return through.IsDone() ? through.Curve() : occ::handle<Geom_BSplineCurve>();
}

// The body of the header, its two bowed sides B-spline faces named as
// roundings.
ShapePtr turned_body() {
  const occ::handle<Geom_BSplineCurve> outer = bowed_quarter(28.0, 4.0, 0.0, kOuterBow);
  const occ::handle<Geom_BSplineCurve> inner = bowed_quarter(12.0, 4.0, kPi, kInnerBow);
  if (outer.IsNull() || inner.IsNull()) {
    return nullptr;
  }
  // Round the outline: the outer side up, across to the cone's upper end,
  // down the cone, down the inner side and back along the bottom.
  const gp_Pnt top = inner->StartPoint();
  const double slant = 51.0 * kPi / 180.0;
  const gp_Pnt upper(top.X() + 3.0 * std::cos(slant), 0.0, top.Z() + 3.0 * std::sin(slant));
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(outer).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(outer->EndPoint(), upper).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(upper, top).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(inner).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(inner->EndPoint(), outer->StartPoint()).Edge());
  CHECK(wire.IsDone());
  if (!wire.IsDone()) {
    return nullptr;
  }
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape turned = BRepPrimAPI_MakeRevol(section, gp_Ax1(gp::Origin(), gp::DZ()), kTurn).Shape();
  BRepBuilderAPI_Sewing sewing(1e-6);
  int bowed = 0;
  for (TopExp_Explorer it(turned, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_SurfaceOfRevolution) {
      ++bowed;
      sewing.Add(BRepBuilderAPI_NurbsConvert(it.Current()).Shape());
    } else {
      sewing.Add(it.Current());
    }
  }
  CHECK(bowed == 2);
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
    std::string name = "R:f" + std::to_string(others++);
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_BSplineSurface) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(it.Current(), props);
      const gp_Pnt centre = props.CentreOfMass();
      name = std::hypot(centre.X(), centre.Y()) > 20.0 ? kOuter : kInner;
    }
    named.push_back({it.Current(), {name}});
  }
  return std::make_shared<Shape>(solid, named);
}

void test_refused_face_leaves_the_others_theirs() {
  const ShapePtr body = turned_body();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(body->face_count() == 7);
  CHECK(body->find_faces(kOuter).size() == 1);
  CHECK(body->find_faces(kInner).size() == 1);
  BRep_Builder builder;
  TopoDS_Compound empty;
  builder.MakeCompound(empty);
  const Shape none(empty);
  const ShapePtr out = detail::canonical_walked(none, *body);
  CHECK(out != nullptr);
  if (!out) {
    return;
  }
  CHECK(out->face_count() == body->face_count());
  CHECK(BRepCheck_Analyzer(out->occt()).IsValid());
  const std::vector<int> outer = out->find_faces(kOuter);
  const std::vector<int> inner = out->find_faces(kInner);
  CHECK(outer.size() == 1);
  CHECK(inner.size() == 1);
  if (outer.size() != 1 || inner.size() != 1) {
    return;
  }
  const BRepAdaptor_Surface taken(out->face(outer.front()));
  CHECK(taken.GetType() == GeomAbs_Torus);
  if (taken.GetType() == GeomAbs_Torus) {
    const gp_Torus torus = taken.Torus();
    std::printf("  outer side: torus %.7f, %.7f about (%.3g, %.3g, %.7f)\n", torus.MajorRadius(),
                torus.MinorRadius(), torus.Location().X(), torus.Location().Y(), torus.Location().Z());
    // (The nearest circle's centre lies 6.87 bows further out, its radius is
    // 5.15 bows smaller.)
    CHECK(std::abs(torus.MajorRadius() - (28.0 + 6.87 * kOuterBow)) < 1e-6);
    CHECK(std::abs(torus.MinorRadius() - (2.0 * std::sqrt(2.0) - 5.15 * kOuterBow)) < 1e-6);
    CHECK(torus.Location().Distance(gp_Pnt(0.0, 0.0, 4.0)) < 1e-6);
    CHECK(torus.Axis().Direction().IsParallel(gp::DZ(), 1e-9));
  }
  // The one refused, with the kernel's surface as before.
  CHECK(BRepAdaptor_Surface(out->face(inner.front())).GetType() == GeomAbs_BSplineSurface);
  const double before = volume_of(body->occt());
  const double after = volume_of(out->occt());
  std::printf("  volume %.6f before, %.6f after\n", before, after);
  CHECK(std::abs(after - before) < 1e-5 * std::abs(before));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(walked_face_refused_alone) {
  test::guarded("test_refused_face_leaves_the_others_theirs", test::test_refused_face_leaves_the_others_theirs);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
