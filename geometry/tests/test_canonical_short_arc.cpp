// SPDX-License-Identifier: MIT
// The analytic curves canonical_dressup gives a dressup's B-spline edges
// (canonical.hpp) along a short arc (mitcad#3885). OCCT's recognition takes
// the line, circle or ellipse lying nearest the curve, and along a short arc
// an ellipse touching the arc's circle can lie nearer than the circle: a
// letter's notch flat 0.048 mm long on a radius of 55, its top edge, became
// an ellipse with radii 56.06 and 55.53 whose centre lay 1.06 mm off the
// rod's axis, and the rounding along that edge failed in OCCT's walk (with
// its circle it builds). Each case is a flat B-spline face (a planar sector
// converted to B-splines, as OCCT's fillet builds its faces) given to
// canonical_dressup as new:
// - its outer edge that ellipse, over the 0.048 mm it had: the face a plane,
//   the edge an arc of radius 55 about the axis, not an ellipse;
// - its outer edge a plain ellipse (radii 10 and 6, a quarter of it): an
//   ellipse still.

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <ElCLib.hxx>
#include <GeomConvert_CurveToAnaCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/canonical.hpp"
#include "check.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// A flat sector bounded by the ellipse arc `outer` (from `first` to `last`),
// the two lines from its ends towards the origin to the radius `inner`, and
// the arc of that radius about the origin between them, converted to
// B-splines (its surface, lines and arcs).
TopoDS_Face spline_sector(const gp_Elips& outer, double first, double last, double inner) {
  const occ::handle<Geom_Curve> ellipse = new Geom_TrimmedCurve(new Geom_Ellipse(outer), first, last);
  const gp_Pnt p0 = ellipse->Value(first);
  const gp_Pnt p1 = ellipse->Value(last);
  const auto towards_origin = [inner](const gp_Pnt& p) {
    const gp_Vec n = gp_Vec(p.X(), p.Y(), 0.0).Normalized();
    return gp_Pnt(n.X() * inner, n.Y() * inner, p.Z());
  };
  const gp_Pnt q0 = towards_origin(p0);
  const gp_Pnt q1 = towards_origin(p1);
  const gp_Circ circle(gp_Ax2(gp_Pnt(0.0, 0.0, p0.Z()), gp::DZ()), inner);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(ellipse).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(p1, q1).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(circle, q0, q1).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(q0, p0).Edge());
  CHECK(wire.IsDone());
  BRepBuilderAPI_MakeFace face(wire.Wire(), true);
  CHECK(face.IsDone());
  BRepBuilderAPI_NurbsConvert convert(face.Face());
  return TopoDS::Face(convert.Shape());
}

// The edge of `face` through `point` (its middle within 1e-6), or null.
TopoDS_Edge edge_through(const TopoDS_Shape& face, const gp_Pnt& point) {
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(TopoDS::Edge(e.Current()), first, last);
    if (!curve.IsNull() && curve->Value(0.5 * (first + last)).Distance(point) < 1e-6) {
      return TopoDS::Edge(e.Current());
    }
  }
  return TopoDS_Edge();
}

// The basis curve of an edge's 3D curve.
occ::handle<Geom_Curve> basis_of(const TopoDS_Edge& edge) {
  double first = 0.0;
  double last = 0.0;
  occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  while (!curve.IsNull() && curve->IsKind(STANDARD_TYPE(Geom_TrimmedCurve))) {
    curve = occ::down_cast<Geom_TrimmedCurve>(curve)->BasisCurve();
  }
  return curve;
}

// The sector of `outer` converted by canonical_dressup; its plane checked,
// and its outer edge's new curve returned (null when not converted).
occ::handle<Geom_Curve> converted_outer(const char* what, const gp_Elips& outer, double first, double last,
                                        double inner) {
  const TopoDS_Face face = spline_sector(outer, first, last, inner);
  const gp_Pnt middle = ElCLib::Value(0.5 * (first + last), outer);
  // What OCCT's own recognition (the nearest of line, circle and ellipse)
  // makes of the B-spline edge, for the output.
  const TopoDS_Edge spline = edge_through(face, middle);
  CHECK(!spline.IsNull());
  if (!spline.IsNull()) {
    double f = 0.0;
    double l = 0.0;
    GeomConvert_CurveToAnaCurve nearest(BRep_Tool::Curve(spline, f, l));
    occ::handle<Geom_Curve> fit;
    double nf = 0.0;
    double nl = 0.0;
    nearest.ConvertToAnalytical(1e-7, fit, f, l, nf, nl);
    std::printf("  %s: OCCT's nearest fit %s (gap %g)\n", what, fit.IsNull() ? "none" : fit->DynamicType()->Name(),
                nearest.Gap());
  }
  BRep_Builder builder;
  TopoDS_Compound none;
  builder.MakeCompound(none);
  const ShapePtr analytic = detail::canonical_dressup(Shape(none), Shape(face));
  CHECK(analytic != nullptr);
  if (!analytic) {
    return occ::handle<Geom_Curve>();
  }
  CHECK(analytic->face_count() == 1);
  CHECK(BRepAdaptor_Surface(analytic->face(0)).GetType() == GeomAbs_Plane);
  const TopoDS_Edge edge = edge_through(analytic->occt(), middle);
  CHECK(!edge.IsNull());
  return edge.IsNull() ? occ::handle<Geom_Curve>() : basis_of(edge);
}

// The reported notch flat's top edge: the ellipse it was given, over its
// 0.048 mm (in the rod's frame: the axis through the origin along Z).
void test_short_arc_touching_ellipse_is_its_circle() {
  const gp_Ax2 axes(gp_Pnt(-1.01193282157059, -0.318105078719469, 76.4221312219052), gp::DZ(),
                    gp_Dir(0.953975095972548, 0.299885838718951, 0.0));
  const gp_Elips ellipse(axes, 56.0607539189081, 55.5278438441855);
  const occ::handle<Geom_Curve> curve =
      converted_outer("short arc", ellipse, 6.28248795387235, 6.2833585052992, 50.0);
  CHECK(!curve.IsNull());
  if (curve.IsNull()) {
    return;
  }
  std::printf("  short arc: converted to %s\n", curve->DynamicType()->Name());
  CHECK(!curve->IsKind(STANDARD_TYPE(Geom_Ellipse)));
  if (curve->IsKind(STANDARD_TYPE(Geom_Circle))) {
    const gp_Circ circle = occ::down_cast<Geom_Circle>(curve)->Circ();
    std::printf("  short arc: radius %.9f, centre %.3g %.3g\n", circle.Radius(), circle.Location().X(),
                circle.Location().Y());
    CHECK(std::abs(circle.Radius() - 55.0) < 1e-4);
    CHECK(std::hypot(circle.Location().X(), circle.Location().Y()) < 1e-3);
  }
}

// A plain ellipse's quarter stays an ellipse.
void test_plain_ellipse_stays_an_ellipse() {
  const gp_Elips ellipse(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ(), gp::DX()), 10.0, 6.0);
  const occ::handle<Geom_Curve> curve = converted_outer("plain ellipse", ellipse, 0.2, 0.2 + kPi / 4.0, 3.0);
  CHECK(!curve.IsNull());
  if (!curve.IsNull()) {
    std::printf("  plain ellipse: converted to %s\n", curve->DynamicType()->Name());
    CHECK(curve->IsKind(STANDARD_TYPE(Geom_Ellipse)));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(canonical_short_arc) {
  test::guarded("test_short_arc_touching_ellipse_is_its_circle",
                [] { test::test_short_arc_touching_ellipse_is_its_circle(); });
  test::guarded("test_plain_ellipse_stays_an_ellipse", [] { test::test_plain_ellipse_stays_an_ellipse(); });
  if (test::failures == 0) {
    std::puts("test_canonical_short_arc: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
