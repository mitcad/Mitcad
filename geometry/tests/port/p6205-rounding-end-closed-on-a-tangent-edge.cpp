// SPDX-License-Identifier: MIT
// Port patch 6205: a rounding's end at a vertex of two sharp edges and one
// tangent edge, closed by a plate whose border on the tangent edge's side
// was a projection that misses its points (mitcad#6205).
//
// A hub, a cylinder of radius 13 about z, and a rib along x: between two
// drafted walls, its back a cylinder of radius 24 about y. The edge between
// the hub and the rib's inner wall is rounded with 2, then the inner wall's
// edge with the back with 2; the two roundings meet along a tangent edge
// that ends at the vertex where the edge between the hub and the back
// begins. That edge, curved and concave, is rounded with 2 from its other
// end (its curve turned, as MitCad's fillet turns a chain that does not
// build from the end given).
//
// The end at the vertex is closed by a plate between the rounding and the
// two sharp edges. A curve laid from one to the other across the tangent
// edge is projected onto the faces on both of its sides for the plate's
// borders. Here that curve keeps off one of the two faces over nearly its
// whole length: the projection is a touch of the face's border, or another
// stretch, and was tied to the border's vertices all the same. Without the
// patch the largest vertex tolerance is 1.18 to 1.26, an edge's curve ending
// that far from its vertex, though the check of the whole shape calls two of
// the three results valid. With it no edge ends off its vertices.
//
// Three sizes: the inner wall 6.295 from the axis (at z = -5) drafted 2
// degrees, 6.5 drafted 2 (the rounding's end a few micrometres off the
// tangent edge's end, so that a border runs there too) and 6.295 drafted
// 2.5. Each result is one valid solid whose edges end at their vertices
// within 0.02, no vertex's tolerance larger, and which adds the few mm^3 of
// a concave rounding with 2 along an edge some 5 long.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools_ReShape.hxx>
#include <NCollection_Map.hxx>
#include <ShapeFix_Shape.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHub    = 13.0; // the hub's radius
constexpr double kBack   = 24.0; // the radius of the rib's back
constexpr double kRadius = 2.0;  // every rounding's
constexpr double kOff    = 0.02; // an edge's end off its vertex, at most
constexpr double kPi     = 3.14159265358979323846;

struct Variant {
  const char* name;
  double      inner; // the inner wall's distance from the axis at z = -5
  double      draft; // of both walls, degrees
};

double inner_y(const Variant& v, double z) {
  return -(v.inner + std::tan(v.draft * kPi / 180.0) * (z + 5.0));
}

double outer_y(const Variant& v, double z) {
  return -(10.0 + std::tan(v.draft * kPi / 180.0) * (z + 40.0));
}

TopoDS_Edge nearest_edge(const TopoDS_Shape& body, const gp_Pnt& p) {
  const TopoDS_Vertex                                           at = BRepBuilderAPI_MakeVertex(p).Vertex();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(body, TopAbs_EDGE, edges);
  TopoDS_Edge best;
  double      best_distance = 1.0e9;
  for (int i = 1; i <= edges.Extent(); ++i) {
    BRepExtrema_DistShapeShape distance(at, edges(i));
    if (distance.IsDone() && distance.Value() < best_distance) {
      best_distance = distance.Value();
      best          = TopoDS::Edge(edges(i));
    }
  }
  return best;
}

// The edge rounded as MitCad rounds: the chain stops where its edges turn.
TopoDS_Shape rounded_as_mitcad(const TopoDS_Shape& body, const TopoDS_Edge& edge) {
  if (body.IsNull() || edge.IsNull()) {
    return TopoDS_Shape();
  }
  BRepFilletAPI_MakeFillet                               fillet(body, ChFi3d_Rational);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  selected.Add(edge);
  fillet.StopChainsAtTurns(selected);
  fillet.Add(kRadius, edge);
  fillet.CarryChainsAcrossNotches();
  return port::built(fillet, "fillet");
}

// The hub and the rib joined, the rib's inner wall rounded into the hub and
// into the rib's back.
TopoDS_Shape hub_and_rib(const Variant& v) {
  const TopoDS_Shape hub =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -20.0), gp_Dir(0.0, 0.0, 1.0)), kHub, 47.0).Shape();
  const TopoDS_Shape back =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, -40.0, 0.0), gp_Dir(0.0, 1.0, 0.0)), kBack, 80.0).Shape();
  BRepBuilderAPI_MakePolygon section;
  section.Add(gp_Pnt(0.0, inner_y(v, -15.0), -15.0));
  section.Add(gp_Pnt(0.0, inner_y(v, 40.0), 40.0));
  section.Add(gp_Pnt(0.0, outer_y(v, 40.0), 40.0));
  section.Add(gp_Pnt(0.0, outer_y(v, -15.0), -15.0));
  section.Close();
  if (!section.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape slab =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(section.Wire(), true).Face(), gp_Vec(60.0, 0.0, 0.0)).Shape();
  const TopoDS_Shape rib    = BRepAlgoAPI_Common(back, slab).Shape();
  const TopoDS_Shape joined = BRepAlgoAPI_Fuse(hub, rib).Shape();
  if (joined.IsNull()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(joined);
  unify.Build();
  const double       foot_y = inner_y(v, 0.0);
  const gp_Pnt       foot(std::sqrt(kHub * kHub - foot_y * foot_y), foot_y, 0.0);
  const TopoDS_Shape footed = rounded_as_mitcad(unify.Shape(), nearest_edge(unify.Shape(), foot));
  if (footed.IsNull()) {
    return TopoDS_Shape();
  }
  // (19.2^2 + 14.4^2 = 24^2.)
  return rounded_as_mitcad(footed, nearest_edge(footed, gp_Pnt(19.2, inner_y(v, 14.4), 14.4)));
}

// The body with one edge's curve turned the other way: the same geometry,
// the edge's first vertex the one it ended at.
TopoDS_Shape with_edge_turned(const TopoDS_Shape& body, const TopoDS_Edge& edge) {
  const TopoDS_Edge             forward = TopoDS::Edge(edge.Oriented(TopAbs_FORWARD));
  double                        from = 0.0, to = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(forward, from, to);
  if (curve.IsNull()) {
    return TopoDS_Shape();
  }
  TopoDS_Vertex first, last;
  TopExp::Vertices(forward, first, last);
  BRepBuilderAPI_MakeEdge make(curve->Reversed(), last, first, curve->ReversedParameter(to),
                               curve->ReversedParameter(from));
  if (!make.IsDone()) {
    return TopoDS_Shape();
  }
  const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape;
  reshape->Replace(forward, make.Edge().Reversed());
  // (Shape healing gives the new edge its curves on the faces.)
  ShapeFix_Shape fix(reshape->Apply(body));
  fix.Perform();
  return fix.Shape();
}

// How far the edges' curves end from their vertices, the largest.
double largest_end_gap(const TopoDS_Shape& shape) {
  double                                                        largest = 0.0;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge             edge = TopoDS::Edge(edges(i).Oriented(TopAbs_FORWARD));
    double                        from = 0.0, to = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, from, to);
    TopoDS_Vertex                 first, last;
    TopExp::Vertices(edge, first, last);
    if (curve.IsNull() || first.IsNull() || last.IsNull()) {
      continue;
    }
    largest = std::max({largest, curve->Value(from).Distance(BRep_Tool::Pnt(first)),
                        curve->Value(to).Distance(BRep_Tool::Pnt(last))});
  }
  return largest;
}

void test_rounding_end_on_a_tangent_edge() {
  const Variant variants[] = {
    {"6.295 drafted 2", 6.295, 2.0}, {"6.5 drafted 2", 6.5, 2.0}, {"6.295 drafted 2.5", 6.295, 2.5}};
  // On the edge between the hub and the rib's back, where that is rounded.
  const double y = -8.7367;
  const double x = std::sqrt(kHub * kHub - y * y);
  const gp_Pnt on_junction(x, y, std::sqrt(kBack * kBack - x * x));
  for (const Variant& v : variants) {
    const TopoDS_Shape given = hub_and_rib(v);
    CHECK(port::valid(given));
    if (given.IsNull()) {
      continue;
    }
    const TopoDS_Shape body = with_edge_turned(given, nearest_edge(given, on_junction));
    CHECK(port::valid(body));
    if (body.IsNull()) {
      continue;
    }
    const double before = port::volume_of(body);
    CHECK(largest_end_gap(body) <= kOff);
    CHECK(port::max_tolerance(body) <= kOff);

    const TopoDS_Shape result = rounded_as_mitcad(body, nearest_edge(body, on_junction));
    CHECK(!result.IsNull());
    if (result.IsNull()) {
      continue;
    }
    const double gap       = largest_end_gap(result);
    const double tolerance = port::max_tolerance(result);
    const double added     = port::volume_of(result) - before;
    std::printf("%s: %s, %d solids, an edge at most %.5f off its vertex, tolerance %.5f, %.3f mm^3 added\n", v.name,
                port::valid(result) ? "valid" : "NOT VALID", port::count_of(result, TopAbs_SOLID), gap, tolerance,
                added);
    CHECK(port::valid(result));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(gap <= kOff);
    CHECK(tolerance <= kOff);
    CHECK(added > 3.0 && added < 7.0);
    // The input as it was.
    CHECK(port::valid(body));
    CHECK(std::abs(port::volume_of(body) - before) <= 1.0e-9 * before);
  }
}

} // namespace

MITCAD_PORT_TEST("6205", test_rounding_end_on_a_tangent_edge);
