// SPDX-License-Identifier: MIT
// Port patch 5595: a rounding whose contour breaks off at a vertex where its
// two faces go on tangent, both contacts of its walk's end within that
// vertex's tolerance, ends in a point at the vertex (mitcad#5595,
// mitcad#6363).
//
// Two top faces meet along an edge that ends at a wall, at a vertex W. The
// angle between them falls along it to 1.5 or 1.6 degrees at a vertex V some
// 0.55 before W. The long edge up to V is sharp and is rounded; the short one
// from V to W is tangent for the rounding (its faces within a tenth of a
// radian), so the contour stops at V, where only the two faces meet. The walk
// runs on past V and ends with both contacts on W. A joint of nearly tangent
// faces leaves such vertices wide; here BRep_Builder::UpdateVertex does, and
// the body stays valid.
//
// Inside: V's tolerance is 1.02 times the distance from V to W, so that both
// contacts lie within it. Without the patch the corner at V takes one of the
// rounding's own two faces for the face at the end, and no valid solid comes
// out. With it the rounding vanishes at V.
// Outside: V's tolerance is 0.95 times that distance. With patch 5595 alone
// the corner was made as before it: no valid solid. Patch 6382 ends the walk
// at V itself, whatever V's tolerance, so that this end is a point as well
// (mitcad#6382).
//
// Two bodies, each with a concave and a convex edge: a flat face meeting a
// ruled one along a parabola, and a ball's cap whose rim is the first
// section of a ruled loft to an ellipse.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <GeomFill.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <Precision.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kDepth  = 8.0; // the walls under the top faces
constexpr double kWidth  = 4.0; // of the ruled face
constexpr double kEndTol = 0.1; // W's tolerance

// The flat body: the faces meet along y = x^2 / (2 kBend), x = 0 to kLength.
constexpr double kLength = 6.0;
constexpr double kBend   = 12.0;
// The cap's rim, a circle at z = 0, and the ball's slope there.
constexpr double kRim      = 6.0;
constexpr double kRimSlope = 0.5;

struct Case {
  const char*  name;
  bool         concave;
  TopoDS_Shape body;
  gp_Pnt       v;      // where the rounded edge ends
  gp_Pnt       w;      // where the tangent edge past it ends
  gp_Pnt       middle; // on the rounded edge
  double       section; // the integral of tan(a/2) - a/2 along the rounded edge, a the faces' angle
};

// The integral of f over a..b by the midpoint rule.
template <typename F>
double integral(const F& f, double a, double b) {
  constexpr int kSteps = 2000;
  const double  h      = (b - a) / kSteps;
  double        sum    = 0.0;
  for (int i = 0; i < kSteps; ++i) {
    sum += f(a + (i + 0.5) * h);
  }
  return sum * h;
}

// A rounding of radius 1 between two flat faces turned by the angle a adds
// or takes this area of its section.
double section_area(double a) {
  return std::tan(0.5 * a) - 0.5 * a;
}

occ::handle<Geom_Curve> parabola(const gp_Pnt& first, const gp_Pnt& middle, const gp_Pnt& last) {
  NCollection_Array1<gp_Pnt> poles(1, 3);
  poles(1) = first;
  poles(2) = middle;
  poles(3) = last;
  return occ::handle<Geom_Curve>(new Geom_BezierCurve(poles));
}

TopoDS_Face face_of(const std::vector<TopoDS_Edge>& edges) {
  BRepBuilderAPI_MakeWire wire;
  for (const TopoDS_Edge& edge : edges) {
    wire.Add(edge);
  }
  return wire.IsDone() ? BRepBuilderAPI_MakeFace(wire.Wire(), true).Face() : TopoDS_Face();
}

// The ruled face between two curves of the same parameters.
TopoDS_Face ruled_face(const occ::handle<Geom_Curve>& first, const occ::handle<Geom_Curve>& last) {
  const occ::handle<Geom_Surface> surface = GeomFill::Surface(first, last);
  return BRepBuilderAPI_MakeFace(surface, Precision::Confusion()).Face();
}

TopoDS_Shape prism_down(const TopoDS_Face& face) {
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, -kDepth)).Shape();
}

gp_Pnt on_parabola(double x) {
  return gp_Pnt(x, x * x / (2.0 * kBend), 0.0);
}

// The top z = 0 beside a ruled one rising (side 1) or falling (side -1) from
// their common edge, at the slope 0.02 + 0.02 (kLength - x)^2 along y.
Case flat_and_ruled(double side) {
  const double tangent = 0.5; // the tangent edge's length along x
  const auto   slope   = [](double x) { return 0.02 + 0.02 * (kLength - x) * (kLength - x); };
  // Each curve is a parabola over x = 0 to kLength, its middle pole on the
  // tangents at its ends: the common edge starts along x, the slope's ends flat.
  const gp_Pnt                  end = on_parabola(kLength);
  const gp_Pnt                  start(0.0, 0.0, 0.0), corner(kLength, -4.0, 0.0), corner_in(0.0, -4.0, 0.0);
  const occ::handle<Geom_Curve> inner = parabola(start, gp_Pnt(0.5 * kLength, 0.0, 0.0), end);
  const occ::handle<Geom_Curve> outer = parabola(gp_Pnt(0.0, kWidth, side * kWidth * slope(0.0)),
                                                 gp_Pnt(0.5 * kLength, kWidth, side * kWidth * slope(kLength)),
                                                 gp_Pnt(kLength, end.Y() + kWidth, side * kWidth * slope(kLength)));
  const TopoDS_Face             flat  = face_of(
    {BRepBuilderAPI_MakeEdge(inner).Edge(), BRepBuilderAPI_MakeEdge(end, corner).Edge(),
     BRepBuilderAPI_MakeEdge(corner, corner_in).Edge(), BRepBuilderAPI_MakeEdge(corner_in, start).Edge()});
  const TopoDS_Shape body = BRepAlgoAPI_Fuse(prism_down(flat), prism_down(ruled_face(inner, outer))).Shape();
  const auto         area = [&slope](double x) {
    const double along = std::sqrt(1.0 + x * x / (kBend * kBend)); // the edge's length per x
    return section_area(std::atan(slope(x) * along)) * along;
  };
  return {side > 0.0 ? "flat, concave" : "flat, convex", side > 0.0, body, on_parabola(kLength - tangent),
          end, on_parabola(0.4 * kLength), integral(area, 0.0, kLength - tangent)};
}

gp_Pnt on_rim(double angle) {
  return gp_Pnt(kRim * std::cos(angle), kRim * std::sin(angle), 0.0);
}

// A quarter of a ball's cap, and a ruled loft from its rim to an ellipse:
// the loft's slope outwards is the ball's at the rim, -kRimSlope, and
// 0.03 + 0.6 (1 - cos(angle)) more (side 1) or less (side -1).
Case cap_and_loft(double side) {
  const double at_v  = 0.09; // the tangent edge's angle on the rim
  const auto   slope = [side](double angle) {
    return -kRimSlope + side * (0.03 + 0.6 * (1.0 - std::cos(angle)));
  };
  const double depth = kRim / kRimSlope; // of the ball's centre under the rim
  const double ball  = std::sqrt(kRim * kRim + depth * depth);
  const double hole  = 2.0; // left open round the axis
  const gp_Pnt rim(kRim, 0.0, 0.0), top(hole, 0.0, std::sqrt(ball * ball - hole * hole) - depth);
  const gp_Pnt foot(kRim, 0.0, -kDepth), foot_in(hole, 0.0, -kDepth);
  const gp_Circ      meridian(gp_Ax2(gp_Pnt(0.0, 0.0, -depth), gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), ball);
  const TopoDS_Face  profile = face_of({BRepBuilderAPI_MakeEdge(meridian, rim, top).Edge(),
                                        BRepBuilderAPI_MakeEdge(top, foot_in).Edge(),
                                        BRepBuilderAPI_MakeEdge(foot_in, foot).Edge(),
                                        BRepBuilderAPI_MakeEdge(foot, rim).Edge()});
  const gp_Ax1       axis(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Shape cap = BRepPrimAPI_MakeRevol(profile, axis, 0.5 * kPi).Shape();

  const occ::handle<Geom_Curve> circle(
    new Geom_Circle(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), kRim));
  const occ::handle<Geom_Curve> inner(new Geom_TrimmedCurve(circle, 0.0, 0.5 * kPi));
  // The outer curve, kWidth outside the rim and kWidth times the slope over
  // it: an ellipse in a leaning plane, its parameter the angle on the rim.
  const double      out    = kRim + kWidth;
  const double      middle = kWidth * slope(0.5 * kPi);
  const double      lean   = kWidth * slope(0.0) - middle;
  const occ::handle<Geom_Curve> ellipse(new Geom_Ellipse(
    gp_Ax2(gp_Pnt(0.0, 0.0, middle), gp_Dir(-lean, 0.0, out), gp_Dir(out, 0.0, lean)),
    std::sqrt(out * out + lean * lean), out));
  const occ::handle<Geom_Curve> outer(new Geom_TrimmedCurve(ellipse, 0.0, 0.5 * kPi));
  const TopoDS_Shape            body = BRepAlgoAPI_Fuse(cap, prism_down(ruled_face(inner, outer))).Shape();
  const auto                    area = [&slope](double angle) {
    return kRim * section_area(std::abs(std::atan(slope(angle)) + std::atan(kRimSlope)));
  };
  return {side > 0.0 ? "cap, concave" : "cap, convex", side > 0.0, body, on_rim(at_v), on_rim(0.0), on_rim(0.9),
          integral(area, at_v, 0.5 * kPi)};
}

// The body, a copy, with its edge through v split there.
TopoDS_Shape split_at(const TopoDS_Shape& body, const gp_Pnt& v) {
  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(body);
  tools.Append(BRepBuilderAPI_MakeVertex(v).Vertex());
  BRepAlgoAPI_Splitter splitter;
  splitter.SetArguments(arguments);
  splitter.SetTools(tools);
  splitter.Build();
  if (!splitter.IsDone() || splitter.HasErrors()) {
    return TopoDS_Shape();
  }
  const TopExp_Explorer solid(splitter.Shape(), TopAbs_SOLID);
  return solid.More() ? BRepBuilderAPI_Copy(solid.Current()).Shape() : TopoDS_Shape();
}

TopoDS_Vertex vertex_at(const TopoDS_Shape& shape, const gp_Pnt& p) {
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(p) < 1.0e-5) {
      return TopoDS::Vertex(v.Current());
    }
  }
  return TopoDS_Vertex();
}

TopoDS_Edge edge_at(const TopoDS_Shape& shape, const gp_Pnt& p) {
  const TopoDS_Vertex                                           at = BRepBuilderAPI_MakeVertex(p).Vertex();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    BRepExtrema_DistShapeShape distance(at, edges(i));
    if (distance.IsDone() && distance.Value() < 1.0e-4) {
      return TopoDS::Edge(edges(i));
    }
  }
  return TopoDS_Edge();
}

// The edge rounded as MitCad rounds: the chain stops where its edges turn.
TopoDS_Shape rounded_as_mitcad(const TopoDS_Shape& body, const TopoDS_Edge& edge, double radius) {
  BRepFilletAPI_MakeFillet                               fillet(body, ChFi3d_Rational);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  selected.Add(edge);
  fillet.StopChainsAtTurns(selected);
  fillet.Add(radius, edge);
  fillet.CarryChainsAcrossNotches();
  return port::built(fillet, "fillet");
}

void check_end(const Case& c, double radius, bool inside) {
  CHECK(port::valid(c.body));
  const TopoDS_Shape body = port::valid(c.body) ? split_at(c.body, c.v) : TopoDS_Shape();
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  const TopoDS_Vertex v = vertex_at(body, c.v), w = vertex_at(body, c.w);
  const TopoDS_Edge   edge = edge_at(body, c.middle);
  CHECK(!v.IsNull() && !w.IsNull() && !edge.IsNull());
  if (v.IsNull() || w.IsNull() || edge.IsNull()) {
    return;
  }
  const double  wide = (inside ? 1.02 : 0.95) * c.v.Distance(c.w);
  BRep_Builder builder;
  builder.UpdateVertex(v, wide);
  builder.UpdateVertex(w, kEndTol);
  CHECK(port::valid(body));
  const double before = port::volume_of(body);

  const TopoDS_Shape result = rounded_as_mitcad(body, edge, radius);
  const bool         valid  = port::valid(result);
  const double       change = result.IsNull() ? 0.0 : port::volume_of(result) - before;
  std::printf("%s, radius %g, V's tolerance %.4f: %s, volume changed by %.4f mm^3 (sections: %.4f)\n", c.name, radius,
              wide, result.IsNull() ? "not built" : valid ? "valid" : "not valid", change,
              radius * radius * c.section);
  // The input as it was.
  CHECK(port::valid(body));
  CHECK(std::abs(port::volume_of(body) - before) <= 1.0e-9 * before);
  CHECK(valid);
  if (!valid) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // One face more, the rounding's, and it ends in a point at V.
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 1);
  CHECK(!vertex_at(result, c.v).IsNull());
  // No wider than the vertex given.
  CHECK(port::max_tolerance(result) <= wide + 0.01);
  // The sections' integral, for flat faces: these bend, by the most where
  // the angle is the largest.
  CHECK((change > 0.0) == c.concave);
  CHECK(std::abs(std::abs(change) - radius * radius * c.section) <= 0.25 * radius * radius * c.section);
}

void check_ends(const Case& c) {
  for (const double radius : {1.0, 2.0}) {
    check_end(c, radius, true);
    check_end(c, radius, false);
  }
}

void test_rounding_ends_in_a_point_beside_a_ruled_face() {
  check_ends(flat_and_ruled(1.0));
  check_ends(flat_and_ruled(-1.0));
}

void test_rounding_ends_in_a_point_between_a_ball_and_a_loft() {
  check_ends(cap_and_loft(1.0));
  check_ends(cap_and_loft(-1.0));
}

} // namespace

MITCAD_PORT_TEST("5595", test_rounding_ends_in_a_point_beside_a_ruled_face);
MITCAD_PORT_TEST("5595", test_rounding_ends_in_a_point_between_a_ball_and_a_loft);
