// SPDX-License-Identifier: MIT
// A walked face with long contacts goes on its torus, though the contacts run
// through their knot spans at another speed each (canonical_walked,
// mitcad#7186, GitHub #1886).
//
// In the reported design the rounding of a tube's rim, 35 mm long on a radius
// of 15.5, lay within 1e-5 of its torus and stayed a B-spline. Its contacts
// were splines of three spans, and the check of the body's volume took one
// Gauss rule over each whole edge: 2.8 mm3 too much before the conversion, so
// that the right torus was refused.
//
// Here the same rounding alone, on a sector of a ring: 2.6 rad about z, from
// 10 to 15.5 off the axis, 40 high, its upper outer edge rounded with 1. The
// rounding is one B-spline face of three spans round the axis, 0.7, 1.1 and
// 0.8 rad, each as long as the others in the parameter. In each span an arc is
// the polynomial of degree 7 with the arc's place and first three derivatives
// at both ends: exact at the knots and up to 3.2e-6 inside the arc between
// them, as a walk's approximation is.
//
// Worked out apart from the program, one rule of 48 points over an edge takes
// 0.65 mm2 off the top and leaves out 2.4 mm3 there and 1.8 mm3 on the
// rounding, of 7284.476; the conversion may move 0.074.

#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Builder.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Torus.hxx>

#include "../src/canonical.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kInner = 10.0;  // the ring's bore
constexpr double kOuter = 15.5;  // its outer radius
constexpr double kHeight = 40.0; // its height
constexpr double kRadius = 1.0;  // the rounding
constexpr int kSpans = 3;
// Where the spans end, round the axis (clear of the surfaces' seams).
constexpr double kEnds[kSpans + 1] = {0.5, 1.2, 2.3, 3.1};
constexpr double kStart = kEnds[0];
constexpr double kEnd = kEnds[kSpans];
constexpr int kDegree = 7;
constexpr int kPoles = kDegree * kSpans + 1;
constexpr double kWithin = 1e-5; // the step of the walk's tolerance that holds the face
const char* const kRounding = "F3:fillet(E{F1:end|F2:side})";

gp_Pnt at(double radius, double angle, double height) {
  return gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), height);
}

// The poles of the unit circle's three arcs (the header's polynomials, each
// span's Bezier poles, the shared ones once).
std::vector<gp_Pnt2d> unit_poles() {
  std::vector<gp_Pnt2d> out(static_cast<std::size_t>(kPoles));
  constexpr int kHalf = (kDegree + 1) / 2;
  for (int span = 0; span < kSpans; ++span) {
    const double turn = kEnds[span + 1] - kEnds[span];
    // From each end inwards: pole i holds the sum over j up to i of
    // (i over j) (7 - j)! / 7! times the j-th derivative along the span.
    for (const bool from_start : {true, false}) {
      const double angle = from_start ? kEnds[span] : kEnds[span + 1];
      const double along = from_start ? turn : -turn;
      for (int i = 0; i < kHalf; ++i) {
        double x = 0.0;
        double y = 0.0;
        double factor = 1.0;
        for (int j = 0; j <= i; ++j) {
          // (The circle's j-th derivative: a quarter turn on each time.)
          x += factor * std::cos(angle + j * kPi / 2.0);
          y += factor * std::sin(angle + j * kPi / 2.0);
          factor *= along * (i - j) / ((j + 1.0) * (kDegree - j));
        }
        const int pole = span * kDegree + (from_start ? i : kDegree - i);
        out[static_cast<std::size_t>(pole)] = gp_Pnt2d(x, y);
      }
    }
  }
  return out;
}

// The rounding's surface: a quarter circle in each half plane of the axis
// (u, from the cylinder to the top), the arcs round it (v, a span from each
// whole number to the next).
occ::handle<Geom_BSplineSurface> rounding_surface() {
  const std::vector<gp_Pnt2d> unit = unit_poles();
  const double radii[3] = {kOuter, kOuter, kOuter - kRadius};
  const double heights[3] = {kHeight - kRadius, kHeight, kHeight};
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, kPoles);
  NCollection_Array2<double> weights(1, 3, 1, kPoles);
  for (int i = 0; i < 3; ++i) {
    for (int j = 0; j < kPoles; ++j) {
      const gp_Pnt2d& on = unit[static_cast<std::size_t>(j)];
      poles.SetValue(i + 1, j + 1, gp_Pnt(radii[i] * on.X(), radii[i] * on.Y(), heights[i]));
      weights.SetValue(i + 1, j + 1, i == 1 ? std::sqrt(0.5) : 1.0);
    }
  }
  NCollection_Array1<double> u_knots(1, 2);
  NCollection_Array1<int> u_mults(1, 2);
  u_knots.SetValue(1, 0.0);
  u_knots.SetValue(2, 1.0);
  u_mults.SetValue(1, 3);
  u_mults.SetValue(2, 3);
  NCollection_Array1<double> v_knots(1, kSpans + 1);
  NCollection_Array1<int> v_mults(1, kSpans + 1);
  for (int k = 0; k <= kSpans; ++k) {
    v_knots.SetValue(k + 1, k);
    v_mults.SetValue(k + 1, k == 0 || k == kSpans ? kDegree + 1 : kDegree);
  }
  return occ::handle<Geom_BSplineSurface>(
      new Geom_BSplineSurface(poles, weights, u_knots, v_knots, u_mults, v_mults, 2, kDegree));
}

// The turn about the axis along a contact, as the curve's parameter runs: a
// line in each span, at the height `height` on a cylinder about the axis.
occ::handle<Geom2d_Curve> uneven_line(double height) {
  NCollection_Array1<gp_Pnt2d> poles(1, kSpans + 1);
  NCollection_Array1<double> knots(1, kSpans + 1);
  NCollection_Array1<int> mults(1, kSpans + 1);
  for (int k = 0; k <= kSpans; ++k) {
    poles.SetValue(k + 1, gp_Pnt2d(kEnds[k], height));
    knots.SetValue(k + 1, k);
    mults.SetValue(k + 1, k == 0 || k == kSpans ? 2 : 1);
  }
  return occ::handle<Geom2d_Curve>(new Geom2d_BSplineCurve(poles, knots, mults, 1));
}

occ::handle<Geom2d_Curve> line(double u, double v, double du, double dv) {
  return occ::handle<Geom2d_Curve>(new Geom2d_Line(gp_Pnt2d(u, v), gp_Dir2d(du, dv)));
}

TopoDS_Edge line_between(const TopoDS_Vertex& from, const TopoDS_Vertex& to) {
  return BRepBuilderAPI_MakeEdge(from, to).Edge();
}

TopoDS_Edge arc_between(double radius, double height, const TopoDS_Vertex& from, const TopoDS_Vertex& to) {
  const gp_Circ circle(gp_Ax2(gp_Pnt(0.0, 0.0, height), gp::DZ(), gp::DX()), radius);
  return BRepBuilderAPI_MakeEdge(circle, from, to).Edge();
}

// The sector's face on a cylinder of `radius` from z = 0 up, its normal away
// from the axis: its lower and upper edges, the upper one's curve on it, and
// its two sides, from the bottom up.
TopoDS_Face cylinder_face(double radius, const TopoDS_Edge& lower, const TopoDS_Edge& upper,
                          const occ::handle<Geom2d_Curve>& on_upper, const TopoDS_Edge& start,
                          const TopoDS_Edge& end) {
  BRep_Builder builder;
  TopoDS_Face face;
  const occ::handle<Geom_Surface> surface =
      new Geom_CylindricalSurface(gp_Ax3(gp::Origin(), gp::DZ(), gp::DX()), radius);
  builder.MakeFace(face, surface, 1e-7);
  builder.UpdateEdge(lower, line(0.0, 0.0, 1.0, 0.0), face, 1e-7);
  builder.UpdateEdge(upper, on_upper, face, kWithin);
  builder.UpdateEdge(start, line(kStart, 0.0, 0.0, 1.0), face, 1e-7);
  builder.UpdateEdge(end, line(kEnd, 0.0, 0.0, 1.0), face, 1e-7);
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  builder.Add(wire, lower.Oriented(TopAbs_FORWARD));
  builder.Add(wire, end.Oriented(TopAbs_FORWARD));
  builder.Add(wire, upper.Oriented(TopAbs_REVERSED));
  builder.Add(wire, start.Oriented(TopAbs_REVERSED));
  wire.Closed(true);
  builder.Add(face, wire);
  return face;
}

// The face of a plane (its normal out of the body) inside `edges`.
TopoDS_Face flat_face(const gp_Pln& plane, const std::vector<TopoDS_Edge>& edges) {
  BRepBuilderAPI_MakeWire wire;
  for (const TopoDS_Edge& edge : edges) {
    wire.Add(edge);
  }
  CHECK(wire.IsDone());
  if (!wire.IsDone()) {
    return TopoDS_Face();
  }
  BRepBuilderAPI_MakeFace face(plane, wire.Wire(), true);
  CHECK(face.IsDone());
  return face.IsDone() ? face.Face() : TopoDS_Face();
}

// The body of the header.
ShapePtr rounded_sector() {
  const TopoDS_Face rounding = BRepBuilderAPI_MakeFace(rounding_surface(), 1e-7).Face();
  // Its edges: on the cylinder, on the top, and its two ends.
  TopoDS_Edge on_cylinder;
  TopoDS_Edge on_top;
  TopoDS_Edge at_start;
  TopoDS_Edge at_end;
  for (TopExp_Explorer it(rounding, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(it.Current().Oriented(TopAbs_FORWARD));
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::abs(middle.Z() - (kHeight - kRadius)) < 1e-4) {
      on_cylinder = edge;
    } else if (std::abs(middle.Z() - kHeight) < 1e-4) {
      on_top = edge;
    } else if (std::abs(std::atan2(middle.Y(), middle.X()) - kStart) < 1e-4) {
      at_start = edge;
    } else {
      at_end = edge;
    }
  }
  CHECK(!on_cylinder.IsNull() && !on_top.IsNull() && !at_start.IsNull() && !at_end.IsNull());
  if (on_cylinder.IsNull() || on_top.IsNull() || at_start.IsNull() || at_end.IsNull()) {
    return nullptr;
  }
  TopoDS_Vertex cylinder_start;
  TopoDS_Vertex cylinder_end;
  TopExp::Vertices(on_cylinder, cylinder_start, cylinder_end);
  TopoDS_Vertex top_start;
  TopoDS_Vertex top_end;
  TopExp::Vertices(on_top, top_start, top_end);
  const auto corner = [](double radius, double angle, double height) {
    return BRepBuilderAPI_MakeVertex(at(radius, angle, height)).Vertex();
  };
  const TopoDS_Vertex outer_start = corner(kOuter, kStart, 0.0);
  const TopoDS_Vertex outer_end = corner(kOuter, kEnd, 0.0);
  const TopoDS_Vertex bore_start = corner(kInner, kStart, 0.0);
  const TopoDS_Vertex bore_end = corner(kInner, kEnd, 0.0);
  const TopoDS_Vertex bore_top_start = corner(kInner, kStart, kHeight);
  const TopoDS_Vertex bore_top_end = corner(kInner, kEnd, kHeight);
  const TopoDS_Edge outer_foot = arc_between(kOuter, 0.0, outer_start, outer_end);
  const TopoDS_Edge bore_foot = arc_between(kInner, 0.0, bore_start, bore_end);
  const TopoDS_Edge bore_rim = arc_between(kInner, kHeight, bore_top_start, bore_top_end);
  const TopoDS_Edge outer_up_start = line_between(outer_start, cylinder_start);
  const TopoDS_Edge outer_up_end = line_between(outer_end, cylinder_end);
  const TopoDS_Edge bore_up_start = line_between(bore_start, bore_top_start);
  const TopoDS_Edge bore_up_end = line_between(bore_end, bore_top_end);
  const TopoDS_Edge foot_start = line_between(bore_start, outer_start);
  const TopoDS_Edge foot_end = line_between(bore_end, outer_end);
  const TopoDS_Edge rim_start = line_between(bore_top_start, top_start);
  const TopoDS_Edge rim_end = line_between(bore_top_end, top_end);
  const gp_Dir before_start(std::sin(kStart), -std::cos(kStart), 0.0);
  const gp_Dir past_end(-std::sin(kEnd), std::cos(kEnd), 0.0);
  // Each face the way out of the body: the rounding's surface and the bore's
  // cylinder have their normals into it.
  const double foot = kHeight - kRadius;
  const std::vector<TopoDS_Face> faces = {
      TopoDS::Face(rounding.Reversed()),
      cylinder_face(kOuter, outer_foot, on_cylinder, uneven_line(foot), outer_up_start, outer_up_end),
      TopoDS::Face(
          cylinder_face(kInner, bore_foot, bore_rim, line(0.0, kHeight, 1.0, 0.0), bore_up_start, bore_up_end)
              .Reversed()),
      flat_face(gp_Pln(gp_Pnt(0.0, 0.0, kHeight), gp::DZ()), {bore_rim, rim_end, on_top, rim_start}),
      flat_face(gp_Pln(gp::Origin(), gp::DZ().Reversed()), {bore_foot, foot_end, outer_foot, foot_start}),
      flat_face(gp_Pln(gp::Origin(), before_start), {foot_start, outer_up_start, at_start, rim_start, bore_up_start}),
      flat_face(gp_Pln(gp::Origin(), past_end), {foot_end, outer_up_end, at_end, rim_end, bore_up_end})};
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  std::vector<Shape::NamedFace> named;
  for (const TopoDS_Face& face : faces) {
    if (face.IsNull()) {
      return nullptr;
    }
    builder.Add(shell, face);
    named.push_back({face, {named.empty() ? std::string(kRounding) : "R:f" + std::to_string(named.size())}});
  }
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  return std::make_shared<Shape>(solid, named);
}

void test_uneven_contact_goes_on_its_torus() {
  const ShapePtr body = rounded_sector();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(body->face_count() == 7);
  CHECK(body->find_faces(kRounding).size() == 1);
  // The ring's section less the corner outside the rounding, turned round.
  const double corner = (kOuter - kRadius) * (1.0 - kPi / 4.0) + (1.0 / 2.0 - 1.0 / 3.0);
  const double exact =
      (kEnd - kStart) * ((kOuter * kOuter - kInner * kInner) / 2.0 * kHeight - corner);
  const double before = volume(*body);
  // (One rule over each whole edge misses it by far more than a conversion
  // may move the volume, 1e-5 of it: what this body is here for.)
  GProp_GProps one_rule;
  BRepGProp::VolumeProperties(body->occt(), one_rule);
  std::printf("  volume %.6f, %.6f worked out, %.6f by one rule over an edge\n", before, exact, one_rule.Mass());
  CHECK(std::abs(before - exact) < 1e-5 * exact);
  CHECK(std::abs(one_rule.Mass() - exact) > 1e-4 * exact);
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
  const double after = volume(*out);
  std::printf("  volume %.6f after\n", after);
  CHECK(std::abs(after - exact) < 1e-5 * exact);
  const std::vector<int> rounding = out->find_faces(kRounding);
  CHECK(rounding.size() == 1);
  if (rounding.size() != 1) {
    return;
  }
  const BRepAdaptor_Surface taken(out->face(rounding.front()));
  CHECK(taken.GetType() == GeomAbs_Torus);
  if (taken.GetType() != GeomAbs_Torus) {
    return;
  }
  const gp_Torus torus = taken.Torus();
  std::printf("  torus %.7f, %.7f, its centre at %.7f\n", torus.MajorRadius(), torus.MinorRadius(),
              torus.Location().Z());
  CHECK(std::abs(torus.MajorRadius() - (kOuter - kRadius)) < kWithin);
  CHECK(std::abs(torus.MinorRadius() - kRadius) < kWithin);
  CHECK(torus.Location().Distance(gp_Pnt(0.0, 0.0, kHeight - kRadius)) < kWithin);
  CHECK(torus.Axis().Direction().IsParallel(gp::DZ(), 1e-9));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(walked_face_uneven_contact) {
  test::guarded("test_uneven_contact_goes_on_its_torus", test::test_uneven_contact_goes_on_its_torus);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
