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
// of a side alone, which takes the whole chain; with OCCT's defaults and
// as MitCad rounds it): valid, 76.4 mm3 added on each side, every new face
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
//
// The second test is the reporter's part of mitcad#4337 (MitCad Cloud
// report 1663): the same junction on a shelled part of other sizes with one
// cross boss, rounded with 3 (test_shelled_cross_boss_junction_ending_on_a_
// rounded_rim says more).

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
const double kAdded = 76.4;   // the material each side's rounding adds (the lab's DRAW case)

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
  CHECK_NEAR_TOL(adds, added, 0.3);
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
  check_rounding(body, port::rounded(body, front, kRadius), front, kAdded, "front");
  check_rounding(body, port::rounded(body, back, kRadius), back, kAdded, "back");
  check_rounding(body, port::rounded(body, both, kRadius), both, 2.0 * kAdded, "both");
  check_rounding(body, rounded_as_mitcad(body, front, kRadius), front, kAdded, "front as MitCad");
  // (Each edge alone takes the whole chain, from either of its directions.)
  for (const TopoDS_Edge& edge : front) {
    check_rounding(body, port::rounded(body, {edge}, kRadius), front, kAdded, "front by one edge");
    check_rounding(body, rounded_as_mitcad(body, {edge}, kRadius), front, kAdded, "front by one edge as MitCad");
  }
  // (The same material on either side, by the body's symmetry about y = 0.)
  const TopoDS_Shape a = port::rounded(body, front, kRadius);
  const TopoDS_Shape b = port::rounded(body, back, kRadius);
  if (!a.IsNull() && !b.IsNull()) {
    CHECK_NEAR_TOL(port::volume_of(a), port::volume_of(b), 1e-3);
  }
}

// ---- The reporter's part of mitcad#4337: shelled, one cross boss ----

namespace shelled {

// The waist's arcs about (0, +-kWaistY), tangent to the bosses about
// (+-30, 0): 60 from the bosses' centres.
const double kWaistY = std::sqrt(60.0 * 60.0 - 30.0 * 30.0);
const double kBossAxisZ = 17.0;  // the cross boss's axis, along y
const double kBoss = 13.0;       // its radius
const double kBossRadius = 3.0;  // the junction's rounding (the drawing's R3)
const double kBossReach = 7.5;   // how far a new face may lie from the junction's edges
const double kBossAdded = 225.9; // the material the rounding adds (the lab's DRAW case)

// An arc of the circle about (x, y, z) in a plane parallel to xy, from
// angle a to b.
TopoDS_Edge arc_at(double x, double y, double z, double r, double a, double b) {
  const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(gp_Pnt(x, y, z), gp::DZ(), gp::DX()), r);
  return BRepBuilderAPI_MakeEdge(occ::handle<Geom_TrimmedCurve>(new Geom_TrimmedCurve(circle, a, b))).Edge();
}

// The waisted web: bosses of radius `boss` about (+-30, 0), the waist's
// arcs of radius `waist`, from z0 up to z1, its top rim rounded with `rim`,
// the bosses' holes of radius `hole` cut.
TopoDS_Shape waisted_web(double boss, double waist, double z0, double z1, double hole, double rim) {
  const double k = std::atan2(kWaistY, 30.0);
  const double pi = test::kPi;
  BRepBuilderAPI_MakeWire wire;
  wire.Add(arc_at(30.0, 0.0, z0, boss, -(pi - k), pi - k));
  wire.Add(arc_at(0.0, kWaistY, z0, waist, -(pi - k), -k));
  wire.Add(arc_at(-30.0, 0.0, z0, boss, k, 2.0 * pi - k));
  wire.Add(arc_at(0.0, -kWaistY, z0, waist, k, pi - k));
  CHECK(wire.IsDone());
  if (!wire.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Face outline = BRepBuilderAPI_MakeFace(wire.Wire(), false).Face();
  const TopoDS_Shape web = BRepPrimAPI_MakePrism(outline, gp_Vec(0.0, 0.0, z1 - z0), false).Shape();
  const std::vector<TopoDS_Edge> top = port::edges_where(web, [&](const gp_Pnt& p) { return at(p, z1); });
  CHECK(top.size() == 4);
  TopoDS_Shape rounded = port::rounded(web, top, rim);
  CHECK(port::valid(rounded));
  if (rounded.IsNull()) {
    return TopoDS_Shape();
  }
  for (const double x : {30.0, -30.0}) {
    rounded = boolean_of(
        BRepAlgoAPI_Cut(rounded, translated(BRepPrimAPI_MakeCylinder(hole, 50.0).Shape(), x, 0.0, -10.0)),
        "boss hole");
  }
  return rounded;
}

// The part as the reporter's drawing gives it: the web 30 high, its rim
// rounded 6, shelled 3 thick open at the bottom (the web offset 3 inwards
// cut away: bosses of radius 17, the waist's arcs of radius 43, from below
// the bottom up to 27, its rim rounded 3, the holes' walls kept as tubes of
// radius 14), a cross boss of radius 13 along y about z = 17 from y = -20
// up to the outer wall joined, the faces merged after each boolean.
TopoDS_Shape part() {
  const TopoDS_Shape outer = waisted_web(20.0, 40.0, 0.0, 30.0, 11.0, 6.0);
  const TopoDS_Shape inner = waisted_web(17.0, 43.0, -5.0, 27.0, 14.0, 3.0);
  if (outer.IsNull() || inner.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape shell = merged(boolean_of(BRepAlgoAPI_Cut(outer, inner), "shell"));
  const TopoDS_Shape cylinder =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, -20.0, kBossAxisZ), gp::DY(), gp::DX()), kBoss, 20.0).Shape();
  const TopoDS_Shape boss = boolean_of(BRepAlgoAPI_Cut(cylinder, outer), "boss up to the wall");
  return merged(boolean_of(BRepAlgoAPI_Fuse(shell, boss), "join"));
}

// The junction's edges: both vertices on the boss, not a line (its seam).
std::vector<TopoDS_Edge> junction(const TopoDS_Shape& body) {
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
    if (BRepAdaptor_Curve(edge).GetType() == GeomAbs_Line) {
      continue;
    }
    bool on = true;
    for (const TopoDS_Vertex& v : {a, b}) {
      const gp_Pnt p = BRep_Tool::Pnt(v);
      on = on && std::abs(std::hypot(p.X(), p.Z() - kBossAxisZ) - kBoss) <= 1e-4;
    }
    if (on) {
      edges.push_back(edge);
    }
  }
  return edges;
}

void check_rounding(const TopoDS_Shape& body, const TopoDS_Shape& result, const std::vector<TopoDS_Edge>& measured,
                    const char* what) {
  CHECK(port::valid(result));
  if (result.IsNull()) {
    std::printf("%s: no result\n", what);
    return;
  }
  const double adds = port::volume_of(result) - port::volume_of(body);
  const double reach = reach_of_new_faces(body, result, measured);
  std::printf("%s: %.3f added, %d faces, new faces within %.3f of the junction\n", what, adds,
              port::count_of(result, TopAbs_FACE), reach);
  CHECK_NEAR_TOL(adds, kBossAdded, 0.3);
  CHECK(reach <= kBossReach);
}

} // namespace shelled

// The reporter's part of mitcad#4337 (MitCad Cloud report 1663): the same
// junction on a shelled part of other sizes, one cross boss on one side of
// the waist. Two bosses of radius 20 joined by a waist of arcs of radius 40,
// 30 high, the top rim rounded 6, shelled 3; a cross boss of radius 13 about
// z = 17 (its top line touching the top plane) up to the waist's outer wall.
// Its junction is one tangent chain of four edges (one split at the boss's
// seam) whose two ends meet at the vertex (0, -5.96, 30), where the boss,
// both pieces of the rim's rounding and the top face touch tangentially.
// Rounded with 3 (the drawing's R3), the whole junction and each of its
// edges alone, with OCCT's defaults and as MitCad rounds it: valid, 225.9 mm3
// added, every new face within 7.5 of the junction's edges (in the OCCT lab,
// case 4337-shelled-cross-boss-junction-ending-on-a-rounded-rim, which also
// rounds the same part not shelled: the same material). It threw
// TopOpeBRepDS_DataStructure::Point in 0.86.0, which had no patch 4147.
void test_shelled_cross_boss_junction_ending_on_a_rounded_rim() {
  const TopoDS_Shape body = shelled::part();
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  std::printf("shelled part %.3f, %d faces\n", port::volume_of(body), port::count_of(body, TopAbs_FACE));
  CHECK(port::count_of(body, TopAbs_FACE) == 28);
  const std::vector<TopoDS_Edge> edges = shelled::junction(body);
  CHECK(edges.size() == 4);
  if (edges.empty()) {
    return;
  }
  shelled::check_rounding(body, port::rounded(body, edges, shelled::kBossRadius), edges, "junction");
  shelled::check_rounding(body, rounded_as_mitcad(body, edges, shelled::kBossRadius), edges, "junction as MitCad");
  // (Each edge alone takes the whole chain.)
  for (const TopoDS_Edge& edge : edges) {
    shelled::check_rounding(body, port::rounded(body, {edge}, shelled::kBossRadius), edges, "one edge");
    shelled::check_rounding(body, rounded_as_mitcad(body, {edge}, shelled::kBossRadius), edges, "one edge as MitCad");
  }
}

} // namespace

MITCAD_PORT_TEST("4147", test_cross_cylinder_junction_ending_on_a_rounded_rim);
MITCAD_PORT_TEST("4147", test_shelled_cross_boss_junction_ending_on_a_rounded_rim);
