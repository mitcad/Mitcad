// SPDX-License-Identifier: MIT
// Port patch 4147: a fillet contour whose two ends meet at one vertex where
// its faces come tangent, the rounding vanishing into it from both ends
// (mitcad#4147, GitHub mitcad/Mitcad#1421).
//
// The body: two bosses of radius 20 at x = +-30 joined by a waisted web
// (arcs of radius 30 about (0, +-40), tangent to the bosses), 24 high, holes
// of radius 11 in the bosses; the top rim rounded with 5; a cylinder of
// radius 10 along y about z = 14 from y = -20 to 20 joined, its top line
// touching the web's top plane, and a hole of radius 6 cut through it, the
// faces merged after each boolean. The cylinder's junction with the web on
// either side is one tangent chain of four edges round under the cylinder
// (one split at its seam) whose two ends meet at the vertex (0, +-5, 24),
// where the cylinder, both pieces of the rim's rounding and the top face
// touch tangentially. Rounded with 2 (each side, both together, each edge
// of a side alone, which takes the whole chain; with OCCT's defaults, a
// side and one of its edges as MitCad rounds it too): valid, 76.4 mm3 added on each side, every new face
// within 5 of the junction's edges (in the OCCT lab, case
// 4147-cross-cylinder-junction-ending-on-a-rounded-rim). Without the patch
// every one throws (TopOpeBRepDS_DataStructure::Point): the stripe, listed
// twice at the vertex, was taken there by its first end twice, its last
// end left without a point; with that alone, the last end cut the spine's
// first edge at the vertex a second time and left its last edge whole, an
// open shell.
//
// The body is built as the lab's DRAW case builds it, call for call (the
// moves as locations, the booleans and the face merge with their DRAW
// defaults).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <set>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <GeomAbs_CurveType.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double kAxisZ = 14.0;   // the cross cylinder's axis, along y
const double kCross = 10.0;   // its radius
const double kRadius = 2.0;   // the junction's rounding
const double kReach = 5.0;    // how far a new face may lie from the junction's edges
const double kAdded = 76.400; // the material each side's rounding adds (the lab's DRAW case)

TopoDS_Shape translated(const TopoDS_Shape& shape, double x, double y, double z) {
  gp_Trsf t;
  t.SetTranslation(gp_Vec(x, y, z));
  return shape.Moved(TopLoc_Location(t));
}

// The result of a boolean its constructor has built.
TopoDS_Shape boolean_of(BRepAlgoAPI_BooleanOperation&& op, const char* what) {
  CHECK(op.IsDone());
  if (!op.IsDone()) {
    std::printf("%s failed\n", what);
    return TopoDS_Shape();
  }
  return op.Shape();
}

TopoDS_Shape merged(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  unify.Build();
  return unify.Shape();
}

// An arc of the circle about (x, y, 0) in the xy plane from angle a to b.
TopoDS_Edge arc(double x, double y, double r, double a, double b) {
  const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(gp_Pnt(x, y, 0.0), gp::DZ(), gp::DX()), r);
  return BRepBuilderAPI_MakeEdge(occ::handle<Geom_TrimmedCurve>(new Geom_TrimmedCurve(circle, a, b))).Edge();
}

// A cylinder along y about (0, y, kAxisZ) from y = y0, `length` long, its
// seam at x = r (DRAW's plane and pcylinder).
TopoDS_Shape cross_cylinder(double r, double y0, double length) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, y0, kAxisZ), gp::DY(), gp::DX()), r, length).Shape();
}

bool at(const gp_Pnt& p, double z) {
  return std::abs(p.Z() - z) <= 1e-6;
}

// The part: the web with its holes, the top rim rounded with 5, the cross
// cylinder joined and its hole cut.
TopoDS_Shape part() {
  const double k = std::atan2(40.0, 30.0);
  const double pi = test::kPi;
  BRepBuilderAPI_MakeWire wire;
  wire.Add(arc(30.0, 0.0, 20.0, -(pi - k), pi - k));
  wire.Add(arc(0.0, 40.0, 30.0, -(pi - k), -k));
  wire.Add(arc(-30.0, 0.0, 20.0, k, 2.0 * pi - k));
  wire.Add(arc(0.0, -40.0, 30.0, k, pi - k));
  CHECK(wire.IsDone());
  const TopoDS_Face outline = BRepBuilderAPI_MakeFace(wire.Wire(), false).Face();
  TopoDS_Shape web = BRepPrimAPI_MakePrism(outline, gp_Vec(0.0, 0.0, 24.0), false).Shape();
  for (const double x : {30.0, -30.0}) {
    web = boolean_of(BRepAlgoAPI_Cut(web, translated(BRepPrimAPI_MakeCylinder(11.0, 30.0).Shape(), x, 0.0, -3.0)),
                     "boss hole");
  }
  // The top rim: the edges at z 24 but the holes' circles.
  const std::vector<TopoDS_Edge> rim = port::edges_where(web, [](const gp_Pnt& p) { return at(p, 24.0); });
  std::vector<TopoDS_Edge> outer;
  for (const TopoDS_Edge& edge : rim) {
    const BRepAdaptor_Curve curve(edge);
    if (!(curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - 11.0) <= 1e-9)) {
      outer.push_back(edge);
    }
  }
  CHECK(outer.size() == 4);
  const TopoDS_Shape rounded = port::rounded(web, outer, 5.0);
  CHECK(port::valid(rounded));
  if (rounded.IsNull()) {
    return TopoDS_Shape();
  }
  TopoDS_Shape body = merged(boolean_of(BRepAlgoAPI_Fuse(rounded, cross_cylinder(kCross, -20.0, 40.0)), "join"));
  return merged(boolean_of(BRepAlgoAPI_Cut(body, cross_cylinder(6.0, -25.0, 50.0)), "cross hole"));
}

// The junction's edges on the side y > 0 (side 1) or y < 0 (side -1): both
// vertices on the cross cylinder, not a line (its seam), not its end circle.
std::vector<TopoDS_Edge> junction(const TopoDS_Shape& body, int side) {
  std::vector<TopoDS_Edge>                                      edges;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(body, TopAbs_EDGE, all);
  for (int i = 1; i <= all.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(all(i));
    TopoDS_Vertex      a, b;
    TopExp::Vertices(edge, a, b);
    if (BRep_Tool::Degenerated(edge) || a.IsNull() || b.IsNull() || a.IsSame(b)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Line) {
      continue;
    }
    bool on = true;
    for (const TopoDS_Vertex& v : {a, b}) {
      const gp_Pnt p = BRep_Tool::Pnt(v);
      on = on && std::abs(std::hypot(p.X(), p.Z() - kAxisZ) - kCross) <= 1e-4;
    }
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (on && middle.Y() * side > 0.0) {
      edges.push_back(edge);
    }
  }
  return edges;
}

// The edges rounded with r as MitCad rounds them: contours stopped at turns
// (the given edges passed through), carried across notches.
TopoDS_Shape rounded_as_mitcad(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double r) {
  BRepFilletAPI_MakeFillet                               maker(body, ChFi3d_Rational);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  maker.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (maker.Contour(edge) == 0) {
      maker.Add(r, edge);
    }
  }
  maker.CarryChainsAcrossNotches();
  return port::built(maker, "fillet as MitCad");
}

// The farthest vertex of the rounding's faces (those on a surface no face
// of the body has: the body's faces the rounding trims keep theirs) from
// the edges rounded.
double reach_of_new_faces(const TopoDS_Shape& body, const TopoDS_Shape& result, const std::vector<TopoDS_Edge>& edges) {
  TopoDS_Compound compound;
  BRep_Builder    builder;
  builder.MakeCompound(compound);
  for (const TopoDS_Edge& edge : edges) {
    builder.Add(compound, edge);
  }
  std::set<const Geom_Surface*> old;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    TopLoc_Location location;
    old.insert(BRep_Tool::Surface(TopoDS::Face(f.Current()), location).get());
  }
  double farthest = 0.0;
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    TopLoc_Location location;
    if (old.count(BRep_Tool::Surface(TopoDS::Face(f.Current()), location).get()) > 0) {
      continue;
    }
    for (TopExp_Explorer v(f.Current(), TopAbs_VERTEX); v.More(); v.Next()) {
      BRepExtrema_DistShapeShape between(v.Current(), compound);
      if (between.IsDone()) {
        farthest = std::max(farthest, between.Value());
      }
    }
  }
  return farthest;
}

// One rounding of the junction: valid, adding `added`, its new faces within
// reach of the junction's edges `measured`.
void check_rounding(const TopoDS_Shape& body, const TopoDS_Shape& result, const std::vector<TopoDS_Edge>& measured,
                    double added, const char* what) {
  CHECK(port::valid(result));
  if (result.IsNull()) {
    std::printf("%s: no result\n", what);
    return;
  }
  const double adds = port::volume_of(result) - port::volume_of(body);
  const double reach = reach_of_new_faces(body, result, measured);
  std::printf("%s: %.3f added, %d faces, new faces within %.3f of the junction\n", what, adds,
              port::count_of(result, TopAbs_FACE), reach);
  CHECK(std::abs(adds - added) < 0.01); // mm3
  CHECK(reach <= kReach);
}

void test_cross_cylinder_junction_ending_on_a_rounded_rim() {
  const TopoDS_Shape body = part();
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  std::printf("body %.3f, %d faces\n", port::volume_of(body), port::count_of(body, TopAbs_FACE));
  CHECK(port::count_of(body, TopAbs_FACE) == 19);
  const std::vector<TopoDS_Edge> front = junction(body, 1);
  const std::vector<TopoDS_Edge> back = junction(body, -1);
  CHECK(front.size() == 4);
  CHECK(back.size() == 4);
  std::vector<TopoDS_Edge> both = front;
  both.insert(both.end(), back.begin(), back.end());
  const TopoDS_Shape a = port::rounded(body, front, kRadius);
  const TopoDS_Shape b = port::rounded(body, back, kRadius);
  check_rounding(body, a, front, kAdded, "front");
  check_rounding(body, b, back, kAdded, "back");
  check_rounding(body, port::rounded(body, both, kRadius), both, 2.0 * kAdded, "both");
  check_rounding(body, rounded_as_mitcad(body, front, kRadius), front, kAdded, "front as MitCad");
  // (Each edge alone takes the whole chain, from either of its directions;
  // which one is picked matters to the patch, not whose call picks it.)
  for (const TopoDS_Edge& edge : front) {
    check_rounding(body, port::rounded(body, {edge}, kRadius), front, kAdded, "front by one edge");
  }
  if (!front.empty()) {
    check_rounding(body, rounded_as_mitcad(body, {front[0]}, kRadius), front, kAdded, "front by one edge as MitCad");
  }
  // (The same material on either side, by the body's symmetry about y = 0.)
  if (!a.IsNull() && !b.IsNull()) {
    CHECK(std::abs(port::volume_of(a) - port::volume_of(b)) < 1e-3); // mm3
  }
}

} // namespace

MITCAD_PORT_TEST("4147", test_cross_cylinder_junction_ending_on_a_rounded_rim);
