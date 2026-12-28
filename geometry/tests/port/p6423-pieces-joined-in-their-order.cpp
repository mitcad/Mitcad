// SPDX-License-Identifier: MIT
// Port patch 6423, its second part: Geom2dConvert::ConcatC1 joins each curve
// after those before it. It let the ends' distances decide, and with a first
// curve shorter than the tolerance the second one went in front of it, turned
// round: the joined curve started at the joint, ran back to the start and on
// to the end.
//
// The face merge (ShapeUpgrade_UnifySameDomain) joins the p-curves of an
// edge's pieces with the tolerance of the vertex between them, a length in
// space where the p-curves of a sphere count in radians. An arc 42.6 mm long on
// a sphere of radius 160, its first 9.8 mm a piece of its own, came out with a
// p-curve 9.8 mm off, and its vertices with that tolerance; a rounding beside
// it was then refused.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

// The farthest the edges of the body lie from their p-curves on its spherical
// face, at 33 points along each.
double off_the_sphere(const TopoDS_Shape& body) {
  double off = 0.0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face&              face    = TopoDS::Face(f.Current());
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    if (!surface->IsUPeriodic()) {
      continue;
    }
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge&              edge  = TopoDS::Edge(e.Current());
      double                          first = 0.0, last = 0.0;
      const occ::handle<Geom_Curve>   curve  = BRep_Tool::Curve(edge, first, last);
      const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
      CHECK(!curve.IsNull() && !pcurve.IsNull());
      if (curve.IsNull() || pcurve.IsNull()) {
        continue;
      }
      for (int k = 0; k <= 32; ++k) {
        const double   t  = first + (last - first) * k / 32.0;
        const gp_Pnt2d uv = pcurve->Value(t);
        off               = std::max(off, curve->Value(t).Distance(surface->Value(uv.X(), uv.Y())));
      }
    }
  }
  return off;
}

// `edge` of the body in two pieces that meet at the parameter `at`, the vertex
// between them of the given tolerance.
TopoDS_Shape split(const TopoDS_Shape& body, const TopoDS_Edge& edge, double at, double tolerance) {
  TopoDS_Edge whole = edge;
  whole.Orientation(TopAbs_FORWARD);
  double                        first = 0.0, last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(whole, first, last);
  TopoDS_Vertex                 start, end, middle;
  TopExp::Vertices(whole, start, end);
  BRep_Builder builder;
  builder.MakeVertex(middle, curve->Value(at), tolerance);
  TopoDS_Wire pieces;
  builder.MakeWire(pieces);
  for (const bool is_first : {true, false}) {
    TopoDS_Edge piece = TopoDS::Edge(whole.EmptyCopied());
    builder.Add(piece, (is_first ? start : middle).Oriented(TopAbs_FORWARD));
    builder.Add(piece, (is_first ? middle : end).Oriented(TopAbs_REVERSED));
    builder.Range(piece, is_first ? first : at, is_first ? at : last);
    builder.Add(pieces, piece);
  }
  const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
  reshape->Replace(whole, pieces);
  return reshape->Apply(body);
}

// A block under a sphere of radius 160: its arc in the plane x = 20 (neither a
// meridian nor a parallel, so its p-curve is a spline) cut 6 mm from one end or
// the other, the vertex there 0.2 mm wide, and the edges merged again. The arc
// starts and ends more than 0.38 from the circle's axes, so that the merge moves
// its p-curve to the new edge's range, which it leaves out within 0.2.
void test_arc_of_two_pieces_merged() {
  constexpr double   kRadius = 160.0;
  BRepAlgoAPI_Common common(BRepPrimAPI_MakeBox(gp_Pnt(20, -110, 50), gp_Pnt(60, -60, 200)).Shape(),
                            BRepPrimAPI_MakeSphere(kRadius).Shape());
  CHECK(common.IsDone());
  if (!common.IsDone()) {
    return;
  }
  const TopoDS_Shape             body = common.Shape();
  const std::vector<TopoDS_Edge> arcs = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.X() - 20.0) < 1e-6 && std::abs(p.Distance(gp_Pnt(0, 0, 0)) - 160.0) < 1e-6;
  });
  CHECK(port::valid(body));
  CHECK(arcs.size() == 1);
  if (arcs.size() != 1) {
    return;
  }
  const int    edges = port::count_of(body, TopAbs_EDGE);
  double       first = 0.0, last = 0.0;
  BRep_Tool::Range(arcs[0], first, last);
  // Several cuts, near either end: ConcatC1 joins two pieces itself only where
  // their directions at the joint agree within 1e-7, and about one cut in four
  // (6 mm from the start, for one) does not. Such pieces the merge joins
  // afterwards, in their order with or without the patch.
  const double        ring = std::sqrt(kRadius * kRadius - 20.0 * 20.0);
  std::vector<double> cuts;
  for (const double piece : {8.0, 10.0, 12.0, 14.0}) {
    cuts.push_back(first + piece / ring);
    cuts.push_back(last - piece / ring);
  }
  for (const double at : cuts) {
    const TopoDS_Shape cut = split(body, arcs[0], at, 0.2);
    CHECK(port::count_of(cut, TopAbs_EDGE) == edges + 1);
    ShapeUpgrade_UnifySameDomain unify(cut, true, false, false);
    unify.Build();
    const TopoDS_Shape merged = unify.Shape();
    const double       off    = off_the_sphere(merged);
    std::printf("the arc cut at %g of %g to %g: %d edges merged into %d, %.3g mm off the sphere's p-curves, largest "
                "tolerance %.3g\n",
                at, first, last, port::count_of(cut, TopAbs_EDGE), port::count_of(merged, TopAbs_EDGE), off,
                port::max_tolerance(merged));
    CHECK(port::valid(merged));
    CHECK(port::count_of(merged, TopAbs_EDGE) == edges);
    CHECK(off < 0.01);
    CHECK(port::max_tolerance(merged) < 0.01);
  }
}

} // namespace
MITCAD_PORT_TEST("6423", test_arc_of_two_pieces_merged);
