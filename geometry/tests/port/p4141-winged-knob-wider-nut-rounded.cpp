// SPDX-License-Identifier: MIT
// Port patch 4141: a fillet guide adjusted at one end keeps the other end
// where it is, and a corner's cut line drops a walked point that lies past
// its end (mitcad#4141).
//
// The body: the winged knob of port test 3765 with the reported design's
// nut width 20 % larger (15.6 instead of 13), its dimensions from the
// design's parameters: a revolved cap (a bottom plane, a cone up to a
// cylinder of radius 23.864 from z 2.8 to 8.035, a torus of radius 5 over
// the rim on to 108 degrees, a cone of 18 degrees down to a bore of radius
// 4.115 at z 8.5) in common with a three-winged prism: a hub of radius
// 10.880, each wing two concave arcs of radius 8.423 from the hub, tangent
// to a tip arc of radius 3.860 that touches the cap's cylinder from inside
// (the body pinched to a line at each tip), the faces merged across their
// seams. The 21 edges where the wings' and the hub's walls meet the top,
// rounded with 1.6 in one fillet as MitCad rounds it and with OCCT's
// defaults: valid, 95.02 mm3 taken away, 42 faces (in the OCCT lab, case
// 4141-winged-knob-wider-nut-rounded).
//
// Without the patch the hub's three roundings are not valid: where each
// meets a side wall's rounding below the cone, both touching the cone, the
// walk of the cut between them stepped past its end there and the end was
// put before that step, so the cut's curve hooked back over its end and
// crossed the hub's rounding's boundary (a self-intersecting wire). The
// patch's other half, the guide adjusted at one end only, shows on the
// import's own body of the design (mitcad#3765), whose surfaces
// are parametrised as the replay builds them: there the guide of a side
// wall's chain to its tip lay up to 1.7 mm off its edges and the walk along
// the tip was refused as twisted.
//
// The body is built as the lab's DRAW case builds it, call for call (the
// moves as locations, the booleans and the face merge with their DRAW
// defaults).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <Geom_Circle.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double kRim = 23.86394312952;
const double kRimZ = 8.0349110002087;
const double kFootZ = 2.80083015283884;
const double kBore = 4.115;
const double kBoreTop = 8.5;
const double kTorus = 5.0;
const double kTopAngle = 108.0 * test::kPi / 180.0;
const double kHub = 10.879647140136;
const double kTip = 3.8603437415648;
const double kTipX = 20.003599387955;
const double kConcave = 8.4225681632606;
const double kConcaveX = 15.437697676944;
const double kConcaveY = 11.402739426431;

// The shape moved by t, as DRAW's ttranslate and trotate move it (its location).
TopoDS_Shape moved(const TopoDS_Shape& shape, const gp_Trsf& t) {
  return shape.Moved(TopLoc_Location(t));
}

TopoDS_Shape translated(const TopoDS_Shape& shape, double x, double y, double z) {
  gp_Trsf t;
  t.SetTranslation(gp_Vec(x, y, z));
  return moved(shape, t);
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

// A cylinder of radius r from z -1 to 23 about (x, y), as pcylinder and
// ttranslate make it (above the cap's top at 13.03).
TopoDS_Shape cylinder(double r, double x, double y) {
  return translated(BRepPrimAPI_MakeCylinder(r, 24.0).Shape(), x, y, -1.0);
}

double top_x() {
  return kRim - kTorus + kTorus * std::cos(kTopAngle);
}

double top_z() {
  return kRimZ + kTorus * std::sin(kTopAngle);
}

// The revolved cap.
TopoDS_Shape cap() {
  const TopoDS_Vertex v1 = BRepBuilderAPI_MakeVertex(gp_Pnt(kBore, 0.0, 0.0));
  const TopoDS_Vertex v2 = BRepBuilderAPI_MakeVertex(gp_Pnt(kRim - 4.0, 0.0, 0.0));
  const TopoDS_Vertex v3 = BRepBuilderAPI_MakeVertex(gp_Pnt(kRim, 0.0, kFootZ));
  const TopoDS_Vertex v4 = BRepBuilderAPI_MakeVertex(gp_Pnt(kRim, 0.0, kRimZ));
  const TopoDS_Vertex v5 = BRepBuilderAPI_MakeVertex(gp_Pnt(top_x(), 0.0, top_z()));
  const TopoDS_Vertex v6 = BRepBuilderAPI_MakeVertex(gp_Pnt(kBore, 0.0, kBoreTop));
  const occ::handle<Geom_Circle> circle =
      new Geom_Circle(gp_Ax2(gp_Pnt(kRim - kTorus, 0.0, kRimZ), gp_Dir(0.0, -1.0, 0.0), gp::DX()), kTorus);
  const occ::handle<Geom_TrimmedCurve> arc = new Geom_TrimmedCurve(circle, 0.0, kTopAngle);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(v1, v2).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(v2, v3).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(v3, v4).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(arc).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(v5, v6).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(v6, v1).Edge());
  CHECK(wire.IsDone());
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(wire.Wire(), false).Face();
  return BRepPrimAPI_MakeRevol(profile, gp_Ax1(gp::Origin(), gp::DZ()), 2.0 * test::kPi, false).Shape();
}

// The hub and the three wings.
TopoDS_Shape winged_prism() {
  TopoDS_Shape pocket = cylinder(kHub, 0.0, 0.0);
  for (const double angle : {0.0, 120.0, 240.0}) {
    BRepBuilderAPI_MakePolygon outline;
    outline.Add(gp_Pnt(0.0, 0.0, -1.0));
    outline.Add(gp_Pnt(kConcaveX, -kConcaveY, -1.0));
    outline.Add(gp_Pnt(kTipX, 0.0, -1.0));
    outline.Add(gp_Pnt(kConcaveX, kConcaveY, -1.0));
    outline.Add(gp_Pnt(0.0, 0.0, -1.0));
    const TopoDS_Face face = BRepBuilderAPI_MakeFace(outline.Wire(), false).Face();
    TopoDS_Shape wing = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 24.0), false).Shape();
    for (const double side : {1.0, -1.0}) {
      wing = boolean_of(BRepAlgoAPI_Cut(wing, cylinder(kConcave, kConcaveX, side * kConcaveY)), "wing cut");
    }
    wing = boolean_of(BRepAlgoAPI_Fuse(wing, cylinder(kTip, kTipX, 0.0)), "tip fuse");
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp::Origin(), gp::DZ()), angle * test::kPi / 180.0);
    pocket = boolean_of(BRepAlgoAPI_Fuse(pocket, moved(wing, turn)), "wing fuse");
  }
  return merged(pocket);
}

// The edges where the walls meet the top: above z 4, not the circles about
// the axis where the cap's own faces meet (the torus with the cylinder and
// with the top cone), not the revolution's seams nor the bore's rim (every
// vertex on y = 0).
std::vector<TopoDS_Edge> top_wall_edges(const TopoDS_Shape& body) {
  std::vector<TopoDS_Edge>                                      edges;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(body, TopAbs_EDGE, all);
  for (int i = 1; i <= all.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(all(i));
    TopoDS_Vertex      a, b;
    TopExp::Vertices(edge, a, b);
    bool low = false, rim = true, join = true, seam = true;
    for (const TopoDS_Vertex& v : {a, b}) {
      const gp_Pnt p = BRep_Tool::Pnt(v);
      const double r = std::hypot(p.X(), p.Y());
      seam = seam && std::abs(p.Y()) <= 1e-6;
      low = low || p.Z() < 4.0;
      rim = rim && std::abs(r - kRim) <= 1e-4 && std::abs(p.Z() - kRimZ) <= 1e-4;
      join = join && std::abs(r - top_x()) <= 1e-4 && std::abs(p.Z() - top_z()) <= 1e-4;
    }
    if (!low && !rim && !join && !seam) {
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

void test_winged_knob_with_a_wider_nut_rounded() {
  const TopoDS_Shape body = merged(boolean_of(BRepAlgoAPI_Common(cap(), winged_prism()), "common"));
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const double volume = port::volume_of(body);
  std::printf("body %.3f, %d faces\n", volume, port::count_of(body, TopAbs_FACE));
  CHECK(std::abs(volume - 6215.635) < 0.01); // mm3
  CHECK(port::count_of(body, TopAbs_FACE) == 21);
  const std::vector<TopoDS_Edge> edges = top_wall_edges(body);
  CHECK(edges.size() == 21);
  const TopoDS_Shape results[2] = {rounded_as_mitcad(body, edges, 1.6), port::rounded(body, edges, 1.6)};
  const char*        makers[2]  = {"as MitCad", "with OCCT's defaults"};
  for (int i = 0; i < 2; ++i) {
    CHECK(port::valid(results[i]));
    if (results[i].IsNull()) {
      std::printf("rounded %s: no result\n", makers[i]);
      continue;
    }
    const double taken = volume - port::volume_of(results[i]);
    std::printf("rounded %s: %.3f taken away, %d faces\n", makers[i], taken, port::count_of(results[i], TopAbs_FACE));
    CHECK(std::abs(taken - 95.016) < 0.01); // mm3
    CHECK(port::count_of(results[i], TopAbs_FACE) == 42);
  }
}

} // namespace

MITCAD_PORT_TEST("4141", test_winged_knob_with_a_wider_nut_rounded);
