// SPDX-License-Identifier: MIT
// A walked face whose contact with a cylinder about its axis is short goes on
// its torus (canonical_walked, mitcad#6647, GitHub #1886).
//
// In the reported design the last piece of a rim's rounding, 3.4 mm long on a
// radius of 15.5, lay within 2e-6 of its torus and stayed a B-spline beside
// the rim's torus. Its contact with the tube was put on the circle through
// three of its points. Along so short an arc that circle's centre lay 4.6e-4
// beside the axis, and as a line round the torus it was 5.9e-5 off at the
// contact's end, more than the 2.4e-5 the fit explains.
//
// Here the same piece alone, on a sector of a ring: 12.4 degrees about z, from
// 13 to 15.5 off the axis, 3 high, its upper outer edge rounded with 1. The
// rounding is a B-spline face, pushed outwards by up to 3e-6 in its middle
// (kBow sin^2) and exact at its two ends. Recomputed apart from the program,
// the circle through three points of its contact with the cylinder (at its
// start, a third and two thirds along) has its centre 4.3e-4 beside the axis,
// and its line round the torus lies 4.7e-5 off at both ends, where 2e-5 is
// explained. The circle where the torus and the cylinder touch is within 3e-6
// of the contact all along.

#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRep_Builder.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_HArray1.hxx>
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
#include <gp_Vec.hxx>

#include "../src/canonical.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kInner = 13.0;  // the ring's bore
constexpr double kOuter = 15.5;  // its outer radius
constexpr double kHeight = 3.0;  // its height
constexpr double kRadius = 1.0;  // the rounding
constexpr double kTurn = 0.2168; // the sector
constexpr double kStart = 0.5;   // from there (clear of the surfaces' seams)
constexpr double kEnd = kStart + kTurn;
constexpr double kBow = 3e-6;
constexpr double kWithin = 1e-5; // the step of the walk's tolerance that holds the face
const char* const kRounding = "F3:fillet(E{F1:end|F2:side})";

gp_Pnt at(double radius, double angle, double height) {
  return gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), height);
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The arc of `radius` about z at `height`, bowed outwards: a cubic spline
// whose parameter is the angle.
occ::handle<Geom_BSplineCurve> bowed_arc(double radius, double height) {
  constexpr int kPoints = 17;
  const occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, kPoints);
  const occ::handle<NCollection_HArray1<double>> angles = new NCollection_HArray1<double>(1, kPoints);
  for (int k = 0; k < kPoints; ++k) {
    const double part = static_cast<double>(k) / (kPoints - 1);
    const double angle = k == kPoints - 1 ? kEnd : kStart + kTurn * part;
    const double out = std::sin(kPi * part);
    points->SetValue(k + 1, at(radius + kBow * out * out, angle, height));
    angles->SetValue(k + 1, angle);
  }
  const auto tangent = [radius](double angle) {
    return gp_Vec(-radius * std::sin(angle), radius * std::cos(angle), 0.0);
  };
  GeomAPI_Interpolate through(points, angles, false, 1e-9);
  through.Load(tangent(kStart), tangent(kEnd), false);
  through.Perform();
  CHECK(through.IsDone());
  return through.IsDone() ? through.Curve() : occ::handle<Geom_BSplineCurve>();
}

// The rounding's surface: a quarter circle in each half plane of the axis
// (u, from the cylinder to the top), the bowed arcs round it (v).
occ::handle<Geom_BSplineSurface> rounding_surface() {
  const double foot = kHeight - kRadius;
  const occ::handle<Geom_BSplineCurve> rows[3] = {bowed_arc(kOuter, foot), bowed_arc(kOuter, kHeight),
                                                  bowed_arc(kOuter - kRadius, kHeight)};
  if (rows[0].IsNull() || rows[1].IsNull() || rows[2].IsNull()) {
    return occ::handle<Geom_BSplineSurface>();
  }
  const int count = rows[0]->NbPoles();
  const int knots = rows[0]->NbKnots();
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, count);
  NCollection_Array2<double> weights(1, 3, 1, count);
  for (int i = 0; i < 3; ++i) {
    CHECK(rows[i]->NbPoles() == count);
    for (int j = 1; j <= count; ++j) {
      poles.SetValue(i + 1, j, rows[i]->Pole(j));
      weights.SetValue(i + 1, j, i == 1 ? std::sqrt(0.5) : 1.0);
    }
  }
  NCollection_Array1<double> u_knots(1, 2);
  NCollection_Array1<int> u_mults(1, 2);
  u_knots.SetValue(1, 0.0);
  u_knots.SetValue(2, 1.0);
  u_mults.SetValue(1, 3);
  u_mults.SetValue(2, 3);
  NCollection_Array1<double> v_knots(1, knots);
  NCollection_Array1<int> v_mults(1, knots);
  for (int j = 1; j <= knots; ++j) {
    v_knots.SetValue(j, rows[0]->Knot(j));
    v_mults.SetValue(j, rows[0]->Multiplicity(j));
  }
  return occ::handle<Geom_BSplineSurface>(
      new Geom_BSplineSurface(poles, weights, u_knots, v_knots, u_mults, v_mults, 2, rows[0]->Degree()));
}

TopoDS_Edge line_between(const TopoDS_Vertex& from, const TopoDS_Vertex& to) {
  return BRepBuilderAPI_MakeEdge(from, to).Edge();
}

TopoDS_Edge arc_between(double radius, double height, const TopoDS_Vertex& from, const TopoDS_Vertex& to) {
  const gp_Circ circle(gp_Ax2(gp_Pnt(0.0, 0.0, height), gp::DZ(), gp::DX()), radius);
  return BRepBuilderAPI_MakeEdge(circle, from, to).Edge();
}

// The sector's face on a cylinder of `radius` from z = 0 to `height`: its
// lower and upper edges (their parameters the angle) and its two sides, from
// the bottom up.
TopoDS_Face cylinder_face(double radius, double height, const TopoDS_Edge& lower, const TopoDS_Edge& upper,
                          const TopoDS_Edge& start, const TopoDS_Edge& end) {
  BRep_Builder builder;
  TopoDS_Face face;
  const occ::handle<Geom_Surface> surface =
      new Geom_CylindricalSurface(gp_Ax3(gp::Origin(), gp::DZ(), gp::DX()), radius);
  builder.MakeFace(face, surface, 1e-7);
  const auto put = [&](const TopoDS_Edge& edge, const gp_Pnt2d& from, const gp_Dir2d& along, double first,
                       double last, double tolerance) {
    const occ::handle<Geom2d_Curve> line = new Geom2d_Line(from, along);
    builder.UpdateEdge(edge, line, face, tolerance);
    builder.Range(edge, first, last);
  };
  put(lower, gp_Pnt2d(0.0, 0.0), gp_Dir2d(1.0, 0.0), kStart, kEnd, 1e-7);
  put(upper, gp_Pnt2d(0.0, height), gp_Dir2d(1.0, 0.0), kStart, kEnd, kWithin);
  put(start, gp_Pnt2d(kStart, 0.0), gp_Dir2d(0.0, 1.0), 0.0, height, 1e-7);
  put(end, gp_Pnt2d(kEnd, 0.0), gp_Dir2d(0.0, 1.0), 0.0, height, 1e-7);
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

TopoDS_Wire outline(const std::vector<TopoDS_Edge>& edges) {
  BRepBuilderAPI_MakeWire wire;
  for (const TopoDS_Edge& edge : edges) {
    wire.Add(edge);
  }
  CHECK(wire.IsDone());
  return wire.IsDone() ? wire.Wire() : TopoDS_Wire();
}

TopoDS_Face flat_face(const gp_Pln& plane, const std::vector<TopoDS_Edge>& edges) {
  const TopoDS_Wire wire = outline(edges);
  if (wire.IsNull()) {
    return TopoDS_Face();
  }
  BRepBuilderAPI_MakeFace face(plane, wire, true);
  CHECK(face.IsDone());
  return face.IsDone() ? face.Face() : TopoDS_Face();
}

// The body of the header.
ShapePtr rounded_sector() {
  const occ::handle<Geom_BSplineSurface> surface = rounding_surface();
  if (surface.IsNull()) {
    return nullptr;
  }
  const TopoDS_Face rounding = BRepBuilderAPI_MakeFace(surface, 1e-7).Face();
  // Its edges: on the cylinder, on the top, and its two ends.
  TopoDS_Edge on_cylinder;
  TopoDS_Edge on_top;
  TopoDS_Edge at_start;
  TopoDS_Edge at_end;
  for (TopExp_Explorer it(rounding, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(it.Current().Oriented(TopAbs_FORWARD));
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    const double angle = std::atan2(middle.Y(), middle.X());
    if (std::abs(middle.Z() - (kHeight - kRadius)) < 1e-4) {
      on_cylinder = edge;
    } else if (std::abs(middle.Z() - kHeight) < 1e-4) {
      on_top = edge;
    } else if (std::abs(angle - kStart) < 1e-4) {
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
  const auto end_plane = [](double angle) {
    return gp_Pln(gp::Origin(), gp_Dir(-std::sin(angle), std::cos(angle), 0.0));
  };
  const std::vector<TopoDS_Face> faces = {
      rounding,
      cylinder_face(kOuter, kHeight - kRadius, outer_foot, on_cylinder, outer_up_start, outer_up_end),
      cylinder_face(kInner, kHeight, bore_foot, bore_rim, bore_up_start, bore_up_end),
      flat_face(gp_Pln(gp_Pnt(0.0, 0.0, kHeight), gp::DZ()), {bore_rim, rim_end, on_top, rim_start}),
      flat_face(gp_Pln(gp::Origin(), gp::DZ()), {bore_foot, foot_end, outer_foot, foot_start}),
      flat_face(end_plane(kStart), {foot_start, outer_up_start, at_start, rim_start, bore_up_start}),
      flat_face(end_plane(kEnd), {foot_end, outer_up_end, at_end, rim_end, bore_up_end})};
  BRepBuilderAPI_Sewing sewing(1e-6);
  for (const TopoDS_Face& face : faces) {
    if (face.IsNull()) {
      return nullptr;
    }
    sewing.Add(face);
  }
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
    const bool rounded = BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_BSplineSurface;
    named.push_back({it.Current(), {rounded ? std::string(kRounding) : "R:f" + std::to_string(others++)}});
  }
  return std::make_shared<Shape>(solid, named);
}

void test_short_contact_goes_on_the_circle_where_the_surfaces_touch() {
  const ShapePtr body = rounded_sector();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(body->face_count() == 7);
  CHECK(body->find_faces(kRounding).size() == 1);
  // The ring's section less the corner outside the rounding, turned round.
  const double corner = (kOuter - kRadius) * (1.0 - kPi / 4.0) + (1.0 / 2.0 - 1.0 / 3.0);
  const double exact = kTurn * ((kOuter * kOuter - kInner * kInner) / 2.0 * kHeight - corner);
  std::printf("  volume %.6f, %.6f worked out\n", volume_of(body->occt()), exact);
  CHECK(std::abs(volume_of(body->occt()) - exact) < 1e-5 * exact);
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
  std::printf("  volume %.6f after\n", volume_of(out->occt()));
  CHECK(std::abs(volume_of(out->occt()) - exact) < 1e-5 * exact);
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
  // Its contacts, circles about the axis itself.
  int contacts = 0;
  for (TopExp_Explorer it(out->face(rounding.front()), TopAbs_EDGE); it.More(); it.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(it.Current()));
    CHECK(curve.GetType() == GeomAbs_Circle);
    if (curve.GetType() != GeomAbs_Circle || curve.Circle().Radius() < 2.0 * kRadius) {
      continue;
    }
    ++contacts;
    const gp_Circ circle = curve.Circle();
    const bool cylinder = circle.Location().Z() < kHeight - 0.5 * kRadius;
    std::printf("  contact: radius %.7f, its centre %.3g beside the axis at %.7f\n", circle.Radius(),
                std::hypot(circle.Location().X(), circle.Location().Y()), circle.Location().Z());
    CHECK(std::hypot(circle.Location().X(), circle.Location().Y()) < 1e-7);
    CHECK(std::abs(circle.Radius() - (cylinder ? kOuter : kOuter - kRadius)) < kWithin);
    CHECK(std::abs(circle.Location().Z() - (cylinder ? kHeight - kRadius : kHeight)) < kWithin);
  }
  CHECK(contacts == 2);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(walked_face_short_contact) {
  test::guarded("test_short_contact_goes_on_the_circle_where_the_surfaces_touch",
                test::test_short_contact_goes_on_the_circle_where_the_surfaces_touch);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
